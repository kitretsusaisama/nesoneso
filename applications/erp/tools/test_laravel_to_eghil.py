import importlib.util
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).with_name("laravel_to_eghil.py")
SPEC = importlib.util.spec_from_file_location("laravel_to_eghil", TOOL)
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)

USERS_PHP = r'''<?php
return new class extends Migration {
    public function up(): void {
        Schema::create('users', function (Blueprint $table) {
            $table->bigIncrements('id');
            $table->string('name');
            $table->string('email')->unique();
            $table->enum('type', ['company', 'client'])->default('company');
            $table->foreignId('created_by')->nullable()->index();
            $table->timestamps();
            $table->foreign('created_by')->references('id')->on('users')->onDelete('cascade');
        });
    }
    public function down(): void { Schema::dropIfExists('users'); }
};
'''

class ConverterTests(unittest.TestCase):
    def test_extracts_columns_constraints_and_foreign_keys(self):
        tables = MOD.parse_php(USERS_PHP)
        self.assertEqual(list(tables), ["users"])
        table = tables["users"]
        cols = table["columns"]
        self.assertEqual(cols["id"]["data_type"], "bigint")
        self.assertFalse(cols["id"]["nullable"])
        self.assertEqual(cols["name"]["data_type"], "character varying")
        self.assertFalse(cols["name"]["nullable"])
        self.assertEqual(cols["type"]["data_type"], "character varying")
        self.assertIn("'company'", cols["type"]["check"])
        self.assertEqual(cols["created_by"]["data_type"], "bigint")
        self.assertTrue(cols["created_by"]["nullable"])
        self.assertEqual(table["primary_key"], ["id"])
        self.assertIn({"column": "created_by", "ref_table": "users", "ref_col": "id", "on_delete": "cascade"}, table["foreign_keys"])

    def test_exports_postgres_pair_and_expected_schema(self):
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "2026_01_01_000000_create_users_table.php"
            src.write_text(USERS_PHP, encoding="utf-8")
            out = Path(tmp) / "migrations"
            out.mkdir()
            expected_path = Path(tmp) / "expected.json"
            source_map = Path(tmp) / "source-map.toml"
            manifest = out / "manifest.toml"
            MOD.convert_sources([src], Path(tmp), out, manifest, expected_path, source_map)
            self.assertTrue(manifest.is_file())
            ups = [p for p in out.glob("*.up.sql") if not p.name.endswith(".mysql.up.sql")]
            self.assertEqual(len(ups), 1)
            mysql_ups = list(out.glob("*.mysql.up.sql"))
            self.assertEqual(len(mysql_ups), 1)
            sql = ups[0].read_text(encoding="utf-8")
            self.assertIn("CREATE TABLE IF NOT EXISTS users", sql)
            self.assertIn("BIGSERIAL PRIMARY KEY", sql)
            self.assertIn("CHECK (type IN ('company', 'client'))", sql)
            self.assertIn("FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE", sql)
            manifest_text = manifest.read_text(encoding="utf-8")
            self.assertIn("mysql_up = ", manifest_text)
            self.assertIn("mysql_down = ", manifest_text)
            self.assertIn("users", expected_path.read_text(encoding="utf-8"))
            self.assertIn(src.name, source_map.read_text(encoding="utf-8"))

    def test_quotes_numeric_defaults_for_string_columns(self):
        tables = MOD.parse_php("Schema::create('flags', function (Blueprint $table) {\n    $table->string('done')->default(0);\n});\n")
        self.assertEqual(tables["flags"]["columns"]["done"]["default"], "'0'")

    def test_keeps_timestamp_use_current_expression(self):
        tables = MOD.parse_php("Schema::create('events', function (Blueprint $table) {\n    $table->timestamp('happened_at')->useCurrent();\n});\n")
        self.assertEqual(tables["events"]["columns"]["happened_at"]["default"], "CURRENT_TIMESTAMP")

    def test_quotes_postgres_reserved_column_names(self):
        tables = MOD.parse_php("Schema::create('emails', function (Blueprint $table) {\n    $table->string('from');\n});\n")
        self.assertIn('"from" VARCHAR(255) NOT NULL', MOD.table_sql(tables["emails"]))

if __name__ == "__main__":
    unittest.main()
