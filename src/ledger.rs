use std::collections::HashMap;

use crate::entity::{Account, ClientId, Transaction, TransactionId};

#[derive(Debug, Default)]
pub struct Ledger {
    accounts: HashMap<ClientId, Account>,
    transactions: HashMap<TransactionId, Transaction>,
}

impl Ledger {
    pub fn new() -> Self {
        Self::default()
    }

    /// Retrieves a mutable reference to an account for the given client ID.
    ///
    /// If the account does not exist, a new one is created and returned.
    pub fn get_account_mut(&mut self, client_id: ClientId) -> &mut Account {
        self.accounts
            .entry(client_id)
            .or_insert_with(|| Account::new(client_id))
    }

    /// Records a transaction in the history
    pub fn insert_transaction(&mut self, tx_id: TransactionId, transaction: Transaction) {
        self.transactions.insert(tx_id, transaction);
    }

    /// Checks if a transaction has already been recorded
    pub fn has_transaction(&self, tx_id: TransactionId) -> bool {
        self.transactions.contains_key(&tx_id)
    }

    /// Retrieves a previously recorded transaction by its ID
    pub fn get_transaction(&self, tx_id: TransactionId) -> Option<Transaction> {
        self.transactions.get(&tx_id).copied()
    }

    /// Consumes the ledger and returns an iterator over the accounts
    pub fn into_accounts(self) -> impl Iterator<Item = Account> {
        self.accounts.into_values()
    }
}
