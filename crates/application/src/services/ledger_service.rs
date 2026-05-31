// LedgerService was removed: `LedgerTransaction::validate_balanced()` is called
// directly inside `TransactionService::execute()` at step 2.
// There is no need for a separate service for a single method that wraps a domain call.
