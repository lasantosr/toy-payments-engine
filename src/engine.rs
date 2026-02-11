use crate::entity::{
    Account, AccountError, ClientId, PositiveDecimal, Transaction, TransactionId, TransactionKind,
};
use crate::ledger::Ledger;
use tracing::instrument;

#[derive(Default)]
pub struct PaymentsEngine {
    ledger: Ledger,
}

impl PaymentsEngine {
    pub fn new() -> Self {
        Self {
            ledger: Ledger::new(),
        }
    }

    /// Processes a single transaction.
    ///
    /// # Errors
    /// Returns `EngineError` if the transaction is invalid or cannot be processed.
    pub fn process_transaction(&mut self, tx: Transaction) -> Result<(), EngineError> {
        match tx.kind {
            TransactionKind::Deposit { tx_id, amount } => {
                self.handle_deposit(tx.client_id, tx_id, amount, tx)
            }
            TransactionKind::Withdrawal { tx_id, amount } => {
                self.handle_withdrawal(tx.client_id, tx_id, amount, tx)
            }
            TransactionKind::Dispute { target_tx_id } => {
                self.handle_dispute(tx.client_id, target_tx_id)
            }
            TransactionKind::Resolve { target_tx_id } => {
                self.handle_resolve(tx.client_id, target_tx_id)
            }
            TransactionKind::Chargeback { target_tx_id } => {
                self.handle_chargeback(tx.client_id, target_tx_id)
            }
        }
    }

    #[instrument(skip(self, tx), level = "debug")]
    fn handle_deposit(
        &mut self,
        client_id: ClientId,
        tx_id: TransactionId,
        amount: PositiveDecimal,
        tx: Transaction,
    ) -> Result<(), EngineError> {
        tracing::debug!("Processing deposit");

        if self.ledger.has_transaction(tx_id) {
            return Err(EngineError::DuplicateTransaction);
        }

        self.ledger.get_account_mut(client_id).try_deposit(amount)?;
        self.ledger.insert_transaction(tx_id, tx);

        Ok(())
    }

    #[instrument(skip(self, tx), level = "debug")]
    fn handle_withdrawal(
        &mut self,
        client_id: ClientId,
        tx_id: TransactionId,
        amount: PositiveDecimal,
        tx: Transaction,
    ) -> Result<(), EngineError> {
        tracing::debug!("Processing withdrawal");

        if self.ledger.has_transaction(tx_id) {
            return Err(EngineError::DuplicateTransaction);
        }

        self.ledger
            .get_account_mut(client_id)
            .try_withdraw(amount)?;
        self.ledger.insert_transaction(tx_id, tx);

        Ok(())
    }

    #[instrument(skip(self), level = "debug")]
    fn handle_dispute(
        &mut self,
        client_id: ClientId,
        target_tx_id: TransactionId,
    ) -> Result<(), EngineError> {
        tracing::debug!("Processing deposit dispute");

        // Find the transaction being disputed to validate the dispute and determine the amount involved
        let orig_tx = self
            .ledger
            .get_transaction(target_tx_id)
            .ok_or(EngineError::TransactionNotFound)?;

        if orig_tx.client_id != client_id {
            return Err(EngineError::ClientMismatch);
        }

        let TransactionKind::Deposit { amount, .. } = orig_tx.kind else {
            return Err(EngineError::InvalidDisputeTarget);
        };

        self.ledger
            .get_account_mut(client_id)
            .try_dispute(target_tx_id, amount)?;

        Ok(())
    }

    #[instrument(skip(self), level = "debug")]
    fn handle_resolve(
        &mut self,
        client_id: ClientId,
        target_tx_id: TransactionId,
    ) -> Result<(), EngineError> {
        tracing::debug!("Processing dispute resolution");

        // If the account has the dispute opened there are no further validations needed
        self.ledger
            .get_account_mut(client_id)
            .try_resolve(target_tx_id)?;

        Ok(())
    }

    #[instrument(skip(self), level = "debug")]
    fn handle_chargeback(
        &mut self,
        client_id: ClientId,
        target_tx_id: TransactionId,
    ) -> Result<(), EngineError> {
        tracing::debug!("Processing dispute chargeback");

        // If the account has the dispute opened there are no further validations needed
        self.ledger
            .get_account_mut(client_id)
            .try_chargeback(target_tx_id)?;

        Ok(())
    }

    /// Consumes the engine and returns an iterator over the final state of accounts
    pub fn into_accounts(self) -> impl Iterator<Item = Account> {
        self.ledger.into_accounts()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error("Transaction not found")]
    TransactionNotFound,
    #[error("Transaction belongs to a different client")]
    ClientMismatch,
    #[error("Only deposits can be disputed")]
    InvalidDisputeTarget,
    #[error("Transaction already exists")]
    DuplicateTransaction,
    #[error("{0}")]
    Account(#[from] AccountError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{AccountError, TransactionKind};
    use crate::pdec;
    use rust_decimal::Decimal;
    use rust_decimal_macros::dec;

    #[test]
    fn test_deposit_success() {
        let mut engine = PaymentsEngine::new();

        assert_eq!(
            engine.process_transaction(make_deposit(1, 100, dec!(50.0))),
            Ok(()),
            "Valid deposit should be processed successfully"
        );

        let account = engine.ledger.get_account_mut(ClientId(1));
        assert_eq!(
            account.available(),
            dec!(50.0),
            "Account balance should reflect the deposited amount"
        );

        let saved_tx = engine.ledger.get_transaction(TransactionId(100));
        assert!(
            saved_tx.is_some(),
            "Transaction should be saved in the ledger"
        );
    }

    #[test]
    fn test_deposit_idempotency() {
        let mut engine = PaymentsEngine::new();
        engine
            .process_transaction(make_deposit(1, 100, dec!(100.0)))
            .expect("Setup deposit failed");

        assert_eq!(
            engine.process_transaction(make_deposit(1, 100, dec!(50.0))),
            Err(EngineError::DuplicateTransaction),
            "Duplicated deposit transaction should be rejected"
        );
    }

    #[test]
    fn test_withdrawal_success() {
        let mut engine = PaymentsEngine::new();
        engine
            .process_transaction(make_deposit(1, 100, dec!(100.0)))
            .expect("Setup deposit failed");

        assert_eq!(
            engine.process_transaction(make_withdrawal(1, 101, dec!(40.0))),
            Ok(()),
            "Valid withdrawal with sufficient funds should succeed"
        );

        let account = engine.ledger.get_account_mut(ClientId(1));
        assert_eq!(
            account.available(),
            dec!(60.0),
            "Balance should decrease after withdrawal"
        );
    }

    #[test]
    fn test_withdrawal_idempotency() {
        let mut engine = PaymentsEngine::new();
        engine
            .process_transaction(make_deposit(1, 100, dec!(100.0)))
            .expect("Setup deposit failed");
        engine
            .process_transaction(make_withdrawal(1, 101, dec!(50.0)))
            .expect("Setup withdrawal failed");

        assert_eq!(
            engine.process_transaction(make_withdrawal(1, 101, dec!(20.0))),
            Err(EngineError::DuplicateTransaction),
            "Duplicated withdrawal transaction should be rejected"
        );
    }

    #[test]
    fn test_withdrawal_insufficient_funds() {
        let mut engine = PaymentsEngine::new();
        engine
            .process_transaction(make_deposit(1, 100, dec!(10.0)))
            .expect("Setup deposit failed");

        let result = engine.process_transaction(make_withdrawal(1, 101, dec!(50.0)));

        assert_eq!(
            result,
            Err(EngineError::Account(AccountError::InsufficientFunds)),
            "Withdrawal exceeding available funds should fail"
        );
    }

    #[test]
    fn test_dispute_transaction_not_found() {
        let mut engine = PaymentsEngine::new();

        assert_eq!(
            engine.process_transaction(make_dispute(1, 999)),
            Err(EngineError::TransactionNotFound),
            "Disputing a non-existent transaction should fail"
        );
    }

    #[test]
    fn test_dispute_client_mismatch() {
        let mut engine = PaymentsEngine::new();
        engine
            .process_transaction(make_deposit(1, 100, dec!(100.0)))
            .expect("Setup deposit failed");

        assert_eq!(
            engine.process_transaction(make_dispute(2, 100)),
            Err(EngineError::ClientMismatch),
            "Disputing another client's transaction should be forbidden"
        );
    }

    #[test]
    fn test_dispute_withdrawal() {
        let mut engine = PaymentsEngine::new();
        engine
            .process_transaction(make_deposit(1, 100, dec!(100.0)))
            .expect("Setup deposit failed");
        engine
            .process_transaction(make_withdrawal(1, 101, dec!(50.0)))
            .expect("Setup withdrawal failed");

        assert_eq!(
            engine.process_transaction(make_dispute(1, 101)),
            Err(EngineError::InvalidDisputeTarget),
            "Disputing a withdrawal should fail"
        );
    }

    #[test]
    fn test_dispute_success() {
        let mut engine = PaymentsEngine::new();
        engine
            .process_transaction(make_deposit(1, 100, dec!(100.0)))
            .expect("Setup deposit failed");

        assert_eq!(
            engine.process_transaction(make_dispute(1, 100)),
            Ok(()),
            "Disputing a valid deposit should succeed"
        );
    }
    #[test]
    fn test_resolve_success() {
        let mut engine = PaymentsEngine::new();
        engine
            .process_transaction(make_deposit(1, 100, dec!(100.0)))
            .expect("Setup deposit failed");
        engine
            .process_transaction(make_dispute(1, 100))
            .expect("Setup dispute failed");

        assert_eq!(
            engine.process_transaction(make_resolve(1, 100)),
            Ok(()),
            "Resolving an active dispute should succeed"
        );

        let account = engine.ledger.get_account_mut(ClientId(1));
        assert_eq!(account.held(), dec!(0.0), "Held funds should be released");
    }

    #[test]
    fn test_chargeback_success() {
        let mut engine = PaymentsEngine::new();
        engine
            .process_transaction(make_deposit(1, 100, dec!(100.0)))
            .expect("Setup deposit failed");
        engine
            .process_transaction(make_dispute(1, 100))
            .expect("Setup dispute failed");

        assert_eq!(
            engine.process_transaction(make_chargeback(1, 100)),
            Ok(()),
            "Chargeback on active dispute should succeed"
        );

        let account = engine.ledger.get_account_mut(ClientId(1));
        assert!(
            account.is_locked(),
            "Account should be locked after chargeback"
        );
    }

    fn make_tx(client: u16, kind: TransactionKind) -> Transaction {
        Transaction {
            client_id: ClientId(client),
            kind,
        }
    }

    fn make_deposit(client: u16, tx_id: u32, amount: Decimal) -> Transaction {
        make_tx(
            client,
            TransactionKind::Deposit {
                tx_id: TransactionId(tx_id),
                amount: pdec!(amount),
            },
        )
    }

    fn make_withdrawal(client: u16, tx_id: u32, amount: Decimal) -> Transaction {
        make_tx(
            client,
            TransactionKind::Withdrawal {
                tx_id: TransactionId(tx_id),
                amount: pdec!(amount),
            },
        )
    }

    fn make_dispute(client: u16, target_tx: u32) -> Transaction {
        make_tx(
            client,
            TransactionKind::Dispute {
                target_tx_id: TransactionId(target_tx),
            },
        )
    }

    fn make_resolve(client: u16, target_tx: u32) -> Transaction {
        make_tx(
            client,
            TransactionKind::Resolve {
                target_tx_id: TransactionId(target_tx),
            },
        )
    }

    fn make_chargeback(client: u16, target_tx: u32) -> Transaction {
        make_tx(
            client,
            TransactionKind::Chargeback {
                target_tx_id: TransactionId(target_tx),
            },
        )
    }
}
