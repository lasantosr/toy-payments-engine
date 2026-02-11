# Toy Payments Engine

A simple, safe, and efficient payments engine implemented in Rust. It processes a stream of transactions from a CSV file and outputs the final state of client accounts.

## Getting Started

To process a transaction file and output the final account states:

```bash
cargo run input_transactions.csv > output_accounts.csv
```

Logs are directed to `stderr`. You can adjust the log level using the `RUST_LOG` environment variable:

```bash
RUST_LOG=debug cargo run input_transactions.csv > output_accounts.csv
```

## Correctness & Testing

The engine's correctness is verified through a multi-layered approach:

- **Type Safety**: Rust's type system is used to enforce data integrity.
- **Unit Testing**: Each layer (entity, engine, and adapter) has its own suite of unit tests. These tests cover edge cases like insufficient funds, duplicate transaction IDs, and invalid dispute flows.
- **Integration Testing**: The [`tests/`](./tests) directory contains integration tests that run the full CLI against real CSV files.
- **Sample Data**: The repository includes [`tests/fixtures/`](./tests/fixtures), which contains sample input CSVs and their expected output balances.
  These are used by the integration tests to ensure the engine handles complex scenarios (like multiple disputes and chargebacks) correctly.

## Design Assumptions

- **Valid Schema**: The program performs basic structural checks and row-level format validations. However, it does not perform exhaustive CSV schema validation, as full-scale data cleansing is beyond the core focus of the payments logic.
- **Pragmatic Architecture**: Clean architecture patterns are simplified for this context by using concrete implementations instead of abstract interfaces.
  This avoids over-engineering while still enforcing a strict separation of concerns between layers.
- **Memory Consumption**: While CSV I/O is fully streamed, the current in-memory implementation stores transaction history to support dispute lookups.
  Memory usage will therefore grow linearly with the number of unique transactions processed.
- **Transaction Semantics**: The `tx` column is interpreted contextually: it acts as a unique identifier for funding operations (Deposit, Withdrawal) and as a *reference pointer* for state modifications (Dispute, Resolve, Chargeback).
  No synthetic IDs are generated for state modification events.
- **Transaction Amounts**: Transaction amounts for deposits and withdrawals must be strictly positive. Transactions with zero or negative amounts are rejected.
- **Financial Precision**: `rust_decimal` is used instead of raw integers to prioritize robust CSV parsing and serialization, ensuring exact precision without the complexity of manual fixed-point scaling.
- **Idempotency**: It is assumed transaction IDs are globally unique. Duplicate transaction IDs for deposits or withdrawals are rejected to maintain ledger integrity.
- **Negative Balances**: If a dispute is initiated for an amount greater than the available balance, the account is allowed to go into negative available balance to ensure funds are correctly held.
- **Dispute Lifecycle**: A transaction can be re-disputed if its previous dispute was resolved.
- **Frozen Accounts**: Once an account is locked due to a chargeback, all subsequent transactions for that client are rejected to prevent further fraud. This includes new disputes or attempts to resolve existing ones.
- **Redundant Amounts**: For dispute, resolve and chargeback transactions, any value provided in the amount column is ignored.
  The system strictly uses the amount from the original transaction being referenced to ensure consistency.
- **Dispute Scope**: Only deposit transactions are eligible for disputes. Disputes targeting withdrawal transactions are logically inconsistent and are ignored to prevent double-spending vulnerabilities.

## CSV Format

### Input Format

The input is a CSV file with headers: `type`, `client`, `tx`, `amount`.

- **type**: The transaction type (`deposit`, `withdrawal`, `dispute`, `resolve`, `chargeback`).
- **client**: A `u16` client ID.
- **tx**: A `u32` transaction ID.
- **amount**: A positive decimal value (e.g., `1.5` or `1.2345`). Required only for deposits and withdrawals.

Example:

```csv
type, client, tx, amount
deposit, 1, 1, 1.0
deposit, 2, 2, 2.0
withdrawal, 1, 3, 1.5
dispute, 2, 2,
```

### Output Format

The output is written to `stdout` with headers: `client`, `available`, `held`, `total`, `locked`.

- **client**: The `u16` client ID.
- **available**: Total funds available for use.
- **held**: Funds currently held due to a dispute.
- **total**: Total funds (available + held).
- **locked**: Boolean (`true`/`false`) indicating if the account is frozen due to a chargeback.

Example:

```csv
client,available,held,total,locked
1,1.5,0.0,1.5,false
2,2.0,0.0,2.0,false
```
