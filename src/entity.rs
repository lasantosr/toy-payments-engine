use rust_decimal::Decimal;
use std::{collections::HashMap, ops::Deref};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClientId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TransactionId(pub u32);

#[derive(Debug, Clone, Copy)]
pub struct Transaction {
    pub client_id: ClientId,
    pub kind: TransactionKind,
}

#[derive(Debug, Clone, Copy)]
pub enum TransactionKind {
    Deposit {
        tx_id: TransactionId,
        amount: PositiveDecimal,
    },
    Withdrawal {
        tx_id: TransactionId,
        amount: PositiveDecimal,
    },
    Dispute {
        target_tx_id: TransactionId,
    },
    Resolve {
        target_tx_id: TransactionId,
    },
    Chargeback {
        target_tx_id: TransactionId,
    },
}

#[derive(Debug)]
pub struct Account {
    client_id: ClientId,
    available: Decimal,
    held: Decimal,
    locked: bool,
    open_disputes: HashMap<TransactionId, PositiveDecimal>,
}

impl Account {
    pub fn new(client_id: ClientId) -> Self {
        Self {
            client_id,
            available: Decimal::ZERO,
            held: Decimal::ZERO,
            locked: false,
            open_disputes: HashMap::new(),
        }
    }

    pub fn client_id(&self) -> ClientId {
        self.client_id
    }

    pub fn available(&self) -> Decimal {
        self.available
    }

    pub fn held(&self) -> Decimal {
        self.held
    }

    /// Returns the total balance of the account (available + held) or `None` if the calculation overflows
    pub fn total(&self) -> Option<Decimal> {
        self.available.checked_add(self.held)
    }

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// Deposits funds into the account, increasing the available balance.
    ///
    /// # Errors
    /// Returns `AccountError::AccountLocked` if the account is frozen, or
    /// `AccountError::ArithmeticOverflow` if the operation result exceeds the decimal limit.
    pub fn try_deposit(&mut self, amount: PositiveDecimal) -> Result<(), AccountError> {
        if self.locked {
            return Err(AccountError::AccountLocked);
        }

        self.available = self
            .available
            .checked_add(*amount)
            .ok_or(AccountError::ArithmeticOverflow)?;

        Ok(())
    }

    /// Withdraws funds from the account, decreasing the available balance.
    ///
    /// # Errors
    /// Returns `AccountError::AccountLocked` if the account is frozen,
    /// `AccountError::InsufficientFunds` if the available balance is too low, or
    /// `AccountError::ArithmeticOverflow` if the operation result exceeds the decimal limit.
    pub fn try_withdraw(&mut self, amount: PositiveDecimal) -> Result<(), AccountError> {
        if self.locked {
            return Err(AccountError::AccountLocked);
        }
        if self.available < *amount {
            return Err(AccountError::InsufficientFunds);
        }

        // The following checked_sub is for safety and consistency, the check above ensures it can't fail
        self.available = self
            .available
            .checked_sub(*amount)
            .ok_or(AccountError::ArithmeticOverflow)?;

        Ok(())
    }

    /// Initiates a dispute for a specific transaction, moving funds from available to held.
    ///
    /// # Errors
    /// Returns `AccountError::AccountLocked` if the account is frozen,
    /// `AccountError::AlreadyDisputed` if this transaction is already under dispute, or
    /// `AccountError::ArithmeticOverflow` if the operation result exceeds the decimal limit.
    pub fn try_dispute(
        &mut self,
        tx_id: TransactionId,
        amount: PositiveDecimal,
    ) -> Result<(), AccountError> {
        if self.locked {
            return Err(AccountError::AccountLocked);
        }
        if self.open_disputes.contains_key(&tx_id) {
            return Err(AccountError::AlreadyDisputed);
        }

        let new_available = self
            .available
            .checked_sub(*amount)
            .ok_or(AccountError::ArithmeticOverflow)?;
        let new_held = self
            .held
            .checked_add(*amount)
            .ok_or(AccountError::ArithmeticOverflow)?;

        self.available = new_available;
        self.held = new_held;
        self.open_disputes.insert(tx_id, amount);

        Ok(())
    }

    /// Resolves an active dispute, returning held funds to the available balance.
    ///
    /// # Errors
    /// Returns `AccountError::AccountLocked` if the account is frozen,
    /// `AccountError::NotDisputed` if the transaction ID is not currently disputed, or
    /// `AccountError::ArithmeticOverflow` if the operation result exceeds the decimal limit.
    pub fn try_resolve(&mut self, tx_id: TransactionId) -> Result<(), AccountError> {
        if self.locked {
            return Err(AccountError::AccountLocked);
        }

        let amount = self
            .open_disputes
            .get(&tx_id)
            .ok_or(AccountError::NotDisputed)?;

        let new_held = self
            .held
            .checked_sub(**amount)
            .ok_or(AccountError::ArithmeticOverflow)?;
        let new_available = self
            .available
            .checked_add(**amount)
            .ok_or(AccountError::ArithmeticOverflow)?;

        self.held = new_held;
        self.available = new_available;
        self.open_disputes.remove(&tx_id);

        Ok(())
    }

    /// Executes a chargeback for an active dispute, removing held funds and locking the account.
    ///
    /// # Errors
    /// Returns `AccountError::AccountLocked` if the account is already frozen,
    /// `AccountError::NotDisputed` if the transaction ID is not currently disputed, or
    /// `AccountError::ArithmeticOverflow` if the operation result exceeds the decimal limit.
    pub fn try_chargeback(&mut self, tx_id: TransactionId) -> Result<(), AccountError> {
        if self.locked {
            return Err(AccountError::AccountLocked);
        }

        let amount = self
            .open_disputes
            .get(&tx_id)
            .ok_or(AccountError::NotDisputed)?;

        let new_held = self
            .held
            .checked_sub(**amount)
            .ok_or(AccountError::ArithmeticOverflow)?;

        self.held = new_held;
        self.locked = true;
        self.open_disputes.remove(&tx_id);

        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AccountError {
    #[error("Account is locked")]
    AccountLocked,
    #[error("Insufficient funds")]
    InsufficientFunds,
    #[error("Transaction is already disputed")]
    AlreadyDisputed,
    #[error("Transaction is not under dispute")]
    NotDisputed,
    #[error("Arithmetic overflow")]
    ArithmeticOverflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PositiveDecimal(Decimal);

impl PositiveDecimal {
    pub fn new(value: Decimal) -> Option<Self> {
        if value > Decimal::ZERO {
            Some(Self(value))
        } else {
            None
        }
    }
}

impl Deref for PositiveDecimal {
    type Target = Decimal;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl TryFrom<Decimal> for PositiveDecimal {
    type Error = &'static str;

    fn try_from(value: Decimal) -> Result<Self, Self::Error> {
        Self::new(value).ok_or("Value must be positive")
    }
}

#[cfg(test)]
#[macro_export]
macro_rules! pdec {
    ($val:literal) => {
        $crate::entity::PositiveDecimal::new(rust_decimal_macros::dec!($val))
            .expect("Value must be positive")
    };
    ($val:expr) => {
        $crate::entity::PositiveDecimal::new($val).expect("Value must be positive")
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_new_account_starts_empty() {
        let account = setup_account();

        assert_eq!(
            account.available(),
            dec!(0),
            "Initial available balance must be 0"
        );
        assert_eq!(account.held(), dec!(0), "Initial held balance must be 0");
        assert_eq!(
            account.total(),
            Some(dec!(0)),
            "Initial total balance must be 0"
        );
        assert!(!account.is_locked(), "New accounts must not be locked");
        assert!(
            account.open_disputes.is_empty(),
            "New accounts must have no active disputes"
        );
    }

    #[test]
    fn test_deposit_success() {
        let mut account = setup_account();
        let amount = pdec!(100.50);

        assert_eq!(
            account.try_deposit(amount),
            Ok(()),
            "Deposit of valid amount should succeed"
        );

        assert_eq!(account.available(), *amount);
        assert_eq!(account.held(), dec!(0));
        assert_eq!(account.total(), Some(*amount));
    }

    #[test]
    fn test_deposit_overflow() {
        let mut account = setup_account();
        account
            .try_deposit(PositiveDecimal::new(Decimal::MAX).unwrap())
            .expect("Setup deposit failed");

        assert_eq!(
            account.try_deposit(pdec!(1)),
            Err(AccountError::ArithmeticOverflow),
            "Deposit that causes overflow should fail gracefully"
        );
    }

    #[test]
    fn test_withdraw_success() {
        let mut account = setup_account();
        account
            .try_deposit(pdec!(100))
            .expect("Setup deposit failed");

        assert_eq!(
            account.try_withdraw(pdec!(50)),
            Ok(()),
            "Withdrawal within limits should succeed"
        );

        assert_eq!(account.available(), dec!(50));
        assert_eq!(account.total(), Some(dec!(50)));
    }

    #[test]
    fn test_withdraw_insufficient_funds() {
        let mut account = setup_account();
        account
            .try_deposit(pdec!(50))
            .expect("Setup deposit failed");

        assert_eq!(
            account.try_withdraw(pdec!(100)),
            Err(AccountError::InsufficientFunds),
            "Should fail with InsufficientFunds when withdrawing > available"
        );

        assert_eq!(
            account.available(),
            dec!(50),
            "Balance should remain unchanged after failed withdrawal"
        );
    }

    #[test]
    fn test_dispute_success() {
        let tx_id = TransactionId(1);
        let mut account = setup_account();
        account
            .try_deposit(pdec!(100))
            .expect("Setup deposit failed");

        assert_eq!(
            account.try_dispute(tx_id, pdec!(50)),
            Ok(()),
            "First dispute should succeed"
        );

        assert_eq!(
            account.available(),
            dec!(50),
            "Available should decrease by disputed amount"
        );
        assert_eq!(
            account.held(),
            dec!(50),
            "Held should increase by disputed amount"
        );
        assert_eq!(
            account.total(),
            Some(dec!(100)),
            "Total should remain constant during dispute"
        );
    }

    #[test]
    fn test_dispute_already_disputed() {
        let tx_id = TransactionId(1);
        let mut account = setup_account();
        account
            .try_deposit(pdec!(100))
            .expect("Setup deposit failed");
        account
            .try_dispute(tx_id, pdec!(50))
            .expect("Setup dispute failed");

        assert_eq!(
            account.try_dispute(tx_id, pdec!(50)),
            Err(AccountError::AlreadyDisputed),
            "Disputing the same tx_id twice should fail"
        );
    }

    #[test]
    fn test_dispute_allows_negative_available() {
        let tx_id = TransactionId(1);
        let mut account = setup_account();
        account
            .try_deposit(pdec!(10))
            .expect("Setup deposit failed");

        assert_eq!(
            account.try_dispute(tx_id, pdec!(100)),
            Ok(()),
            "Dispute should succeed even if it causes negative available balance"
        );

        assert_eq!(account.available(), dec!(-90));
        assert_eq!(account.held(), dec!(100));
        assert_eq!(account.total(), Some(dec!(10)));
    }

    #[test]
    fn test_dispute_underflow() {
        let mut account = setup_account();
        account.available = Decimal::MIN;

        assert_eq!(
            account.try_dispute(TransactionId(1), pdec!(1)),
            Err(AccountError::ArithmeticOverflow),
            "Dispute that causes underflow should fail gracefully"
        );
    }

    #[test]
    fn test_resolve_success() {
        let tx_id = TransactionId(1);
        let mut account = setup_account();
        account
            .try_deposit(pdec!(100))
            .expect("Setup deposit failed");
        account
            .try_dispute(tx_id, pdec!(50))
            .expect("Setup dispute failed");

        assert_eq!(
            account.try_resolve(tx_id),
            Ok(()),
            "Resolving an existing dispute should succeed"
        );

        assert_eq!(
            account.available(),
            dec!(100),
            "Funds should return to available"
        );
        assert_eq!(account.held(), dec!(0), "Held funds should be cleared");
        assert!(
            account.open_disputes.is_empty(),
            "Dispute record should be removed after resolution"
        );
    }

    #[test]
    fn test_resolve_not_disputed() {
        let tx_id = TransactionId(1);
        let mut account = setup_account();

        assert_eq!(
            account.try_resolve(tx_id),
            Err(AccountError::NotDisputed),
            "Resolving a non-existent dispute should fail"
        );
    }

    #[test]
    fn test_resolve_overflow() {
        let tx_id = TransactionId(1);
        let amount = pdec!(10);
        let mut account = setup_account();
        account.try_deposit(amount).expect("Setup deposit failed");
        account
            .try_dispute(tx_id, amount)
            .expect("Setup dispute failed");

        account.available = Decimal::MAX;

        assert_eq!(
            account.try_resolve(tx_id),
            Err(AccountError::ArithmeticOverflow),
            "Resolve that causes overflow in available should fail gracefully"
        );
    }

    #[test]
    fn test_chargeback_success() {
        let tx_id = TransactionId(1);
        let mut account = setup_account();
        account
            .try_deposit(pdec!(100))
            .expect("Setup deposit failed");
        account
            .try_dispute(tx_id, pdec!(50))
            .expect("Setup dispute failed");

        assert_eq!(
            account.try_chargeback(tx_id),
            Ok(()),
            "Chargeback on existing dispute should succeed"
        );

        assert_eq!(
            account.available(),
            dec!(50),
            "Available should remain reduced"
        );
        assert_eq!(
            account.held(),
            dec!(0),
            "Held funds should be destroyed/withdrawn"
        );
        assert_eq!(
            account.total(),
            Some(dec!(50)),
            "Total should decrease reflecting the loss"
        );
        assert!(
            account.is_locked(),
            "Account must be locked after chargeback"
        );
        assert!(
            account.open_disputes.is_empty(),
            "Dispute record should be removed after chargeback"
        );
    }

    #[test]
    fn test_chargeback_not_disputed() {
        let tx_id = TransactionId(1);
        let mut account = setup_account();

        assert_eq!(
            account.try_chargeback(tx_id),
            Err(AccountError::NotDisputed),
            "Chargeback on a non-existent dispute should fail"
        );
    }

    #[test]
    fn test_chargeback_underflow() {
        let tx_id = TransactionId(1);
        let amount = pdec!(10);
        let mut account = setup_account();
        account.try_deposit(amount).expect("Setup deposit failed");
        account
            .try_dispute(tx_id, amount)
            .expect("Setup dispute failed");

        account.held = Decimal::MIN;

        assert_eq!(
            account.try_chargeback(tx_id),
            Err(AccountError::ArithmeticOverflow),
            "Chargeback that causes underflow in held should fail gracefully"
        );
    }

    #[test]
    fn test_locked_account_security() {
        let tx_id = TransactionId(1);
        let mut account = setup_account();
        account
            .try_deposit(pdec!(100))
            .expect("Setup deposit failed");
        account
            .try_dispute(tx_id, pdec!(50))
            .expect("Setup dispute failed");
        account
            .try_chargeback(tx_id)
            .expect("Setup chargeback failed");
        assert!(account.is_locked());

        assert_eq!(
            account.try_deposit(pdec!(10)),
            Err(AccountError::AccountLocked),
            "Deposit should be rejected when locked"
        );
        assert_eq!(
            account.try_withdraw(pdec!(10)),
            Err(AccountError::AccountLocked),
            "Withdrawal should be rejected when locked"
        );
        assert_eq!(
            account.try_dispute(TransactionId(2), pdec!(10)),
            Err(AccountError::AccountLocked),
            "New disputes should be rejected when locked"
        );
        assert_eq!(
            account.try_resolve(TransactionId(2)),
            Err(AccountError::AccountLocked),
            "Resolves should be rejected when locked"
        );
        assert_eq!(
            account.try_chargeback(TransactionId(2)),
            Err(AccountError::AccountLocked),
            "Chargebacks should be rejected when locked"
        );
    }

    fn setup_account() -> Account {
        Account::new(ClientId(1))
    }
}
