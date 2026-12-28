-- Reverse of 20261228000237_2026_11_17_000001_add_address_and_zip_code_to_candidates_table
ALTER TABLE candidates DROP COLUMN IF EXISTS address;
ALTER TABLE candidates DROP COLUMN IF EXISTS zip_code;
