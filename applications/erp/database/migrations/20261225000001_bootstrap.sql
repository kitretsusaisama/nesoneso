-- Bootstrap marker for the standalone ERP application.
-- Its presence keeps the EGHIL pair runner from falling back to framework-level
-- embedded migrations that do not belong to this application.
SELECT 1;
