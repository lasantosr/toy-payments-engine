use std::io::{Read, Write};

use crate::entity::{
    Account, ClientId, PositiveDecimal, Transaction, TransactionId, TransactionKind,
};
use anyhow::Context;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum InputTransactionType {
    Deposit,
    Withdrawal,
    Dispute,
    Resolve,
    Chargeback,
}

#[derive(Debug, Deserialize)]
struct InputRecord {
    r#type: InputTransactionType,
    client: u16,
    tx: u32,
    amount: Option<Decimal>,
}

impl TryFrom<InputRecord> for Transaction {
    type Error = anyhow::Error;

    fn try_from(record: InputRecord) -> Result<Self, Self::Error> {
        let client_id = ClientId(record.client);
        let tx_id = TransactionId(record.tx);

        let kind = match record.r#type {
            InputTransactionType::Deposit => {
                let amount = record
                    .amount
                    .ok_or_else(|| anyhow::anyhow!("Missing amount for deposit"))?
                    .round_dp_with_strategy(4, RoundingStrategy::ToZero);
                let amount = PositiveDecimal::new(amount)
                    .ok_or_else(|| anyhow::anyhow!("Deposit amount must be positive"))?;
                TransactionKind::Deposit { tx_id, amount }
            }
            InputTransactionType::Withdrawal => {
                let amount = record
                    .amount
                    .ok_or_else(|| anyhow::anyhow!("Missing amount for withdrawal"))?
                    .round_dp_with_strategy(4, RoundingStrategy::ToZero);
                let amount = PositiveDecimal::new(amount)
                    .ok_or_else(|| anyhow::anyhow!("Withdrawal amount must be positive"))?;
                TransactionKind::Withdrawal { tx_id, amount }
            }
            InputTransactionType::Dispute => TransactionKind::Dispute {
                target_tx_id: tx_id,
            },
            InputTransactionType::Resolve => TransactionKind::Resolve {
                target_tx_id: tx_id,
            },
            InputTransactionType::Chargeback => TransactionKind::Chargeback {
                target_tx_id: tx_id,
            },
        };

        Ok(Transaction { client_id, kind })
    }
}

/// Reads transactions from a CSV input and returns an iterator of parsed transactions or errors
pub fn read_transactions<R: Read>(
    reader: R,
) -> Result<impl Iterator<Item = Result<Transaction, anyhow::Error>>, anyhow::Error> {
    let mut csv_reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .trim(csv::Trim::All)
        .from_reader(reader);

    if csv_reader.headers()?.is_empty() {
        return Err(anyhow::anyhow!("CSV file is empty or missing headers"));
    }

    let mut it = csv_reader
        .into_deserialize::<InputRecord>()
        .map(|result| {
            result
                .map_err(|e| anyhow::anyhow!(e).context("Failed to parse CSV record"))
                .and_then(|record| record.try_into().context("Invalid CSV record"))
        })
        .peekable();

    if it.peek().is_none() {
        return Err(anyhow::anyhow!("CSV file has no transaction records"));
    }

    Ok(it)
}

#[derive(Debug, Serialize)]
struct OutputRecord {
    client: u16,
    available: Decimal,
    held: Decimal,
    total: Decimal,
    locked: bool,
}

impl From<Account> for OutputRecord {
    fn from(account: Account) -> Self {
        Self {
            client: account.client_id().0,
            available: account.available().round_dp(4),
            held: account.held().round_dp(4),
            // In case of arithmetic overflow we fall back to -1 while still reporting available and held correctly
            total: account.total().unwrap_or(Decimal::NEGATIVE_ONE).round_dp(4),
            locked: account.is_locked(),
        }
    }
}

/// Writes accounts to a CSV output
pub fn write_accounts<W: Write>(
    writer: W,
    accounts: impl Iterator<Item = Account>,
) -> Result<(), anyhow::Error> {
    let mut csv_writer = csv::Writer::from_writer(writer);

    for account in accounts {
        let record: OutputRecord = account.into();
        csv_writer.serialize(record)?;
    }

    csv_writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{ClientId, TransactionId, TransactionKind};
    use rust_decimal_macros::dec;
    use std::io::Cursor;

    #[test]
    fn test_read_empty_file_fails() {
        let csv_data = "";
        let reader = Cursor::new(csv_data);
        let result = read_transactions(reader);
        assert!(result.is_err());
        let err_msg = format!("{:#}", result.err().unwrap());
        assert!(err_msg.contains("empty or missing headers"));
    }

    #[test]
    fn test_read_header_only_file_fails() {
        let csv_data = "type,client,tx,amount\n";
        let reader = Cursor::new(csv_data);
        let result = read_transactions(reader);
        assert!(result.is_err());
        let err_msg = format!("{:#}", result.err().unwrap());
        assert!(err_msg.contains("no transaction records"));
    }

    #[test]
    fn test_read_transactions() {
        let csv_data = "\
type, client, tx, amount
deposit, 1, 1, 1.0
deposit, 2, 2, 2.0
deposit, 1, 3, 2.0
withdrawal, 1, 4, 1.5
withdrawal, 2, 5, 3.0
dispute,1,1,
resolve,1,1,
dispute,2,2,
chargeback,2,2,";

        let reader = Cursor::new(csv_data);

        let transactions = read_transactions(reader)
            .expect("Should initialize reader")
            .map(|r| r.expect("Should parse correctly"))
            .collect::<Vec<_>>();

        assert_eq!(transactions.len(), 9);

        assert_eq!(transactions[0].client_id, ClientId(1));
        match transactions[0].kind {
            TransactionKind::Deposit { tx_id, amount } => {
                assert_eq!(tx_id, TransactionId(1));
                assert_eq!(*amount, dec!(1.0));
            }
            _ => panic!("First transaction should be a deposit"),
        }

        assert_eq!(transactions[8].client_id, ClientId(2));
        match transactions[8].kind {
            TransactionKind::Chargeback { target_tx_id } => {
                assert_eq!(target_tx_id, TransactionId(2));
            }
            _ => panic!("Last transaction should be a chargeback"),
        }
    }

    #[test]
    fn test_read_invalid_transaction_type() {
        let csv_data = "type,client,tx,amount\ninvalid,1,1,1.0";
        let reader = Cursor::new(csv_data);
        let results = read_transactions(reader)
            .expect("Should initialize reader")
            .collect::<Vec<_>>();
        assert!(results[0].is_err());
    }

    #[test]
    fn test_read_missing_amount_for_deposit() {
        let csv_data = "type,client,tx,amount\ndeposit,1,1,";
        let reader = Cursor::new(csv_data);
        let results = read_transactions(reader)
            .expect("Should initialize reader")
            .collect::<Vec<_>>();
        assert!(results[0].is_err());
        let err = results[0].as_ref().unwrap_err();
        let err_msg = format!("{:#}", err);
        assert!(err_msg.contains("Missing amount"));
    }

    #[test]
    fn test_read_missing_amount_for_withdrawal() {
        let csv_data = "type,client,tx,amount\nwithdrawal,1,1,";
        let reader = Cursor::new(csv_data);
        let results = read_transactions(reader)
            .expect("Should initialize reader")
            .collect::<Vec<_>>();
        assert!(results[0].is_err());
        let err = results[0].as_ref().unwrap_err();
        let err_msg = format!("{:#}", err);
        assert!(err_msg.contains("Missing amount"));
    }

    #[test]
    fn test_read_malformed_numeric() {
        let csv_data = "type,client,tx,amount\ndeposit,abc,1,1.0";
        let reader = Cursor::new(csv_data);
        let results = read_transactions(reader)
            .expect("Should initialize reader")
            .collect::<Vec<_>>();
        assert!(results[0].is_err());
    }

    #[test]
    fn test_read_dispute_ignoring_redundant_amount() {
        let csv_data = "type,client,tx,amount\ndispute,1,1,100.0";
        let reader = Cursor::new(csv_data);
        let transactions = read_transactions(reader)
            .expect("Should initialize reader")
            .map(|r| r.expect("Should parse even with redundant amount"))
            .collect::<Vec<_>>();

        assert_eq!(transactions.len(), 1);
        if let TransactionKind::Dispute { target_tx_id } = transactions[0].kind {
            assert_eq!(target_tx_id, TransactionId(1));
        } else {
            panic!("Should be a dispute");
        }
    }

    #[test]
    fn test_read_decimal_truncation() {
        let csv_data = "type,client,tx,amount\ndeposit,1,1,1.23456";
        let reader = Cursor::new(csv_data);
        let transactions = read_transactions(reader)
            .expect("Should initialize reader")
            .map(|r| r.expect("Should parse"))
            .collect::<Vec<_>>();

        if let TransactionKind::Deposit { amount, .. } = transactions[0].kind {
            assert_eq!(*amount, dec!(1.2345));
        } else {
            panic!("Should be a deposit");
        }
    }

    #[test]
    fn test_read_non_positive_amount() {
        let csv_data = "type,client,tx,amount\ndeposit,1,1,0.0";
        let reader = Cursor::new(csv_data);
        let results = read_transactions(reader)
            .expect("Should initialize reader")
            .collect::<Vec<_>>();
        assert!(results[0].is_err());
        let err = results[0].as_ref().unwrap_err();
        assert!(format!("{:#}", err).contains("Deposit amount must be positive"));

        let csv_data = "type,client,tx,amount\nwithdrawal,1,1,-1.0";
        let reader = Cursor::new(csv_data);
        let results = read_transactions(reader)
            .expect("Should initialize reader")
            .collect::<Vec<_>>();
        assert!(results[0].is_err());
        let err = results[0].as_ref().unwrap_err();
        assert!(format!("{:#}", err).contains("Withdrawal amount must be positive"));
    }

    #[test]
    fn test_write_accounts_matches_format() {
        let mut acc1 = Account::new(ClientId(1));
        acc1.try_deposit(PositiveDecimal::new(dec!(1.5)).unwrap())
            .unwrap();
        let mut acc2 = Account::new(ClientId(2));
        acc2.try_deposit(PositiveDecimal::new(dec!(2.0)).unwrap())
            .unwrap();
        let accounts = vec![acc1, acc2];

        let mut writer = Vec::new();
        write_accounts(&mut writer, accounts.into_iter()).expect("Should write successfully");
        let output = String::from_utf8(writer).expect("Should be valid UTF-8");

        assert!(output.contains("client,available,held,total,locked"));
        assert!(output.contains("1,1.5,0.0,1.5,false"));
        assert!(output.contains("2,2.0,0.0,2.0,false"));
    }
}
