#!/usr/bin/env python3
"""Convert Laravel Blueprint migrations into EGHIL PostgreSQL migration pairs.

Scope: Schema::create / Schema::table Blueprint statements used by the Laravel
core + WorkDo migrations. Generates reversible PostgreSQL pairs, a manifest that
satisfies eghil-postgres pair scanning, an expected-schema JSON for parity tests,
and a source map from Laravel files to generated pairs.
"""
from __future__ import annotations

import argparse
import ast
import json
import re
from pathlib import Path

TABLE_VAR_MAP = {
    "$tableNames['permissions']": "'permissions'",
    "$tableNames['roles']": "'roles'",
    "$tableNames['model_has_permissions']": "'model_has_permissions'",
    "$tableNames['model_has_roles']": "'model_has_roles'",
    "$tableNames['role_has_permissions']": "'role_has_permissions'",
    "$pivotPermission": "'permission_id'",
    "$pivotRole": "'role_id'",
    "$columnNames['model_morph_key']": "'model_id'",
    "$columnNames['role_pivot_key']": "'role_id'",
    "$columnNames['permission_pivot_key']": "'permission_id'",
}

COLUMN_TYPES = {
    "string": lambda a: f"VARCHAR({a[1] if len(a) > 1 else 255})",
    "text": lambda a: "TEXT",
    "mediumText": lambda a: "TEXT",
    "longText": lambda a: "TEXT",
    "longtext": lambda a: "TEXT",
    "integer": lambda a: "INTEGER",
    "unsignedInteger": lambda a: "INTEGER",
    "unsignedBigInteger": lambda a: "BIGINT",
    "foreignId": lambda a: "BIGINT",
    "unsignedTinyInteger": lambda a: "SMALLINT",
    "bigInteger": lambda a: "BIGINT",
    "boolean": lambda a: "BOOLEAN",
    "decimal": lambda a: f"NUMERIC({a[1]}, {a[2]})",
    "float": lambda a: "DOUBLE PRECISION",
    "date": lambda a: "DATE",
    "timestamp": lambda a: "TIMESTAMP(0) WITHOUT TIME ZONE",
    "dateTime": lambda a: "TIMESTAMP(0) WITHOUT TIME ZONE",
    "json": lambda a: "JSONB",
    "enum": lambda a: "VARCHAR(255)",
    "uuid": lambda a: "UUID",
}

PG_DATA_TYPE = {
    "VARCHAR": "character varying",
    "TEXT": "text",
    "INTEGER": "integer",
    "BIGINT": "bigint",
    "SMALLINT": "smallint",
    "BOOLEAN": "boolean",
    "NUMERIC": "numeric",
    "DOUBLE PRECISION": "double precision",
    "DATE": "date",
    "TIMESTAMP(0) WITHOUT TIME ZONE": "timestamp without time zone",
    "JSONB": "jsonb",
    "UUID": "uuid",
}

PG_RESERVED = {
    "all", "analyse", "analyze", "and", "any", "array", "as", "asc", "asymmetric",
    "both", "case", "cast", "check", "collate", "column", "constraint", "create",
    "current_catalog", "current_date", "current_role", "current_time",
    "current_timestamp", "current_user", "default", "deferrable", "desc", "distinct",
    "do", "else", "end", "except", "false", "fetch", "for", "foreign", "from", "grant",
    "group", "having", "in", "initially", "intersect", "into", "lateral", "leading",
    "limit", "localtime", "localtimestamp", "not", "null", "offset", "on", "only", "or",
    "order", "placing", "primary", "references", "returning", "select", "session_user",
    "some", "symmetric", "system_user", "table", "then", "to", "trailing", "true",
    "union", "unique", "user", "using", "variadic", "when", "where", "window", "with",
}

def _pg_ident(name: str) -> str:
    return f'"{name}"' if name.lower() in PG_RESERVED else name

def _strip_teams_blocks(text: str) -> str:
    out, i = [], 0
    pattern = re.compile(r"if\s*\([^)]*(?:\$teams|config\('permission\.testing'\))[^)]*\)\s*\{")
    while i < len(text):
        match = pattern.search(text, i)
        if not match:
            out.append(text[i:])
            break
        out.append(text[i:match.start()])
        j, depth = match.end(), 1
        while j < len(text) and depth:
            if text[j] == "{":
                depth += 1
            elif text[j] == "}":
                depth -= 1
            j += 1
        i = j
    return "".join(out)

def _normalise(text: str) -> str:
    for old, new in TABLE_VAR_MAP.items():
        text = text.replace(old, new)
    return _strip_teams_blocks(text)

def _split_args(raw: str) -> list[str]:
    args, buf, depth, quote = [], [], 0, None
    for ch in raw:
        if quote:
            buf.append(ch)
            if ch == quote and (len(buf) < 2 or buf[-2] != "\\"):
                quote = None
            continue
        if ch in ("'", '"'):
            quote = ch
            buf.append(ch)
        elif ch in "([":
            depth += 1
            buf.append(ch)
        elif ch in ")]":
            depth -= 1
            buf.append(ch)
        elif ch == "," and depth == 0:
            args.append("".join(buf).strip())
            buf = []
        else:
            buf.append(ch)
    if "".join(buf).strip():
        args.append("".join(buf).strip())
    return args

def _parse_value(raw: str):
    raw = raw.strip()
    if raw in ("true", "True"):
        return True
    if raw in ("false", "False"):
        return False
    if raw in ("null", "None"):
        return None
    if raw.startswith("[") and raw.endswith("]"):
        cleaned = re.sub(r"\btrue\b", "True", raw)
        cleaned = re.sub(r"\bfalse\b", "False", cleaned)
        cleaned = re.sub(r"\bnull\b", "None", cleaned)
        try:
            return ast.literal_eval(cleaned)
        except (ValueError, SyntaxError):
            return raw
    if len(raw) >= 2 and raw[0] == raw[-1] and raw[0] in ("'", '"'):
        return raw[1:-1].replace("\\'", "'").replace('\\"', '"')
    try:
        return int(raw)
    except ValueError:
        pass
    try:
        return float(raw)
    except ValueError:
        return raw

def _parse_calls(statement: str):
    s = re.sub(r"//[^\n]*|/\*.*?\*/", "", statement, flags=re.S).strip()
    if not s.startswith("$table->"):
        return []
    s = s[len("$table->"):]
    calls = []
    while s:
        match = re.match(r"([A-Za-z_]\w*)", s)
        if not match:
            break
        name = match.group(1)
        s = s[match.end():].lstrip()
        args = []
        if s.startswith("("):
            depth, quote, j = 1, None, 1
            while j < len(s) and depth:
                ch = s[j]
                if quote:
                    if ch == quote and s[j - 1] != "\\":
                        quote = None
                elif ch in ("'", '"'):
                    quote = ch
                elif ch == "(":
                    depth += 1
                elif ch == ")":
                    depth -= 1
                j += 1
            args = [_parse_value(a) for a in _split_args(s[1:j - 1])]
            s = s[j:].lstrip()
        calls.append((name, args))
        if s.startswith("->"):
            s = s[2:].lstrip()
        else:
            break
    return calls

def _sql_default(value) -> str:
    if isinstance(value, bool):
        return "TRUE" if value else "FALSE"
    if isinstance(value, (int, float)):
        return str(value)
    if value is None:
        return "NULL"
    return "'" + str(value).replace("'", "''") + "'"

def _new_table(name: str) -> dict:
    return {"name": name, "columns": {}, "primary_key": [], "foreign_keys": [], "indexes": [], "uniques": [], "checks": []}

def _add_index(table: dict, cols: list[str], unique: bool = False):
    kind = "uniques" if unique else "indexes"
    entry = {"columns": cols}
    if entry not in table[kind]:
        table[kind].append(entry)

def _parse_blueprint_body(table: dict, body: str):
    for raw_stmt in re.findall(r"\$table->[^;]+", body):
        calls = _parse_calls(raw_stmt)
        if not calls:
            continue
        method, args = calls[0]
        if method in ("engine", "dropColumn", "dropTimestamps", "comment"):
            continue
        if method in ("id", "bigIncrements"):
            col = args[0] if args and isinstance(args[0], str) else "id"
            table["columns"][col] = {"sql": "BIGSERIAL", "nullable": False, "default": None, "primary": True, "data_type": "bigint", "check": None}
            table["primary_key"].append(col)
            continue
        if method in ("timestamps", "nullableTimestamps"):
            for col in ("created_at", "updated_at"):
                table["columns"][col] = {"sql": "TIMESTAMP(0) WITHOUT TIME ZONE", "nullable": True, "default": None, "primary": False, "data_type": "timestamp without time zone", "check": None}
            continue
        if method == "rememberToken":
            table["columns"]["remember_token"] = {"sql": "VARCHAR(100)", "nullable": True, "default": None, "primary": False, "data_type": "character varying", "check": None}
            continue
        if method == "morphs":
            base = args[0]
            table["columns"][f"{base}_type"] = {"sql": "VARCHAR(255)", "nullable": False, "default": None, "primary": False, "data_type": "character varying", "check": None}
            table["columns"][f"{base}_id"] = {"sql": "BIGINT", "nullable": False, "default": None, "primary": False, "data_type": "bigint", "check": None}
            _add_index(table, [f"{base}_type", f"{base}_id"])
            continue
        if method == "foreign":
            col = args[0]
            ref = {"column": col, "ref_table": None, "ref_col": "id", "on_delete": None}
            for name, a in calls[1:]:
                if name == "references" and a:
                    ref["ref_col"] = a[0]
                elif name == "on" and a:
                    ref["ref_table"] = a[0]
                elif name == "onDelete" and a:
                    ref["on_delete"] = str(a[0]).lower()
            if ref["ref_table"]:
                table["foreign_keys"].append(ref)
            continue
        if method in ("index", "unique", "primary"):
            cols = args[0] if args and isinstance(args[0], list) else ([args[0]] if args and isinstance(args[0], str) else [])
            if method == "primary":
                table["primary_key"].extend(cols)
            else:
                _add_index(table, cols, unique=(method == "unique"))
            continue
        if method not in COLUMN_TYPES:
            continue
        col = args[0] if args and isinstance(args[0], str) else ("uuid" if method == "uuid" else None)
        if not col:
            continue
        sql_type = COLUMN_TYPES[method](args)
        data_type = PG_DATA_TYPE["VARCHAR" if sql_type.startswith("VARCHAR") else "NUMERIC" if sql_type.startswith("NUMERIC") else sql_type]
        col_def = {"sql": sql_type, "nullable": False, "default": None, "primary": False, "data_type": data_type, "check": None}
        if method == "enum" and len(args) > 1 and isinstance(args[1], list):
            values = ", ".join("'" + str(v).replace("'", "''") + "'" for v in args[1])
            col_def["check"] = f"{col} IN ({values})"
        for name, a in calls[1:]:
            if name == "nullable":
                col_def["nullable"] = True
            elif name == "default" and a:
                col_def["default"] = _sql_default(a[0])
            elif name == "useCurrent":
                col_def["default"] = "CURRENT_TIMESTAMP"
            elif name == "primary":
                col_def["primary"] = True
                col_def["nullable"] = False
                table["primary_key"].append(col)
            elif name == "unique":
                _add_index(table, [col], unique=True)
            elif name == "index":
                _add_index(table, [col])
            elif name in ("constrained", "references", "on", "onDelete"):
                ref = next((c for c in calls[1:] if c[0] in ("constrained", "references", "on")), None)
                if name == "constrained":
                    ref_table = a[0] if a else col.removesuffix("_id") + "s"
                    col_def["reference"] = {"ref_table": ref_table, "ref_col": "id"}
                elif name == "references" and a:
                    existing = col_def.setdefault("reference", {"ref_table": None, "ref_col": "id"})
                    existing["ref_col"] = a[0]
                elif name == "on" and a:
                    existing = col_def.setdefault("reference", {"ref_table": None, "ref_col": "id"})
                    existing["ref_table"] = a[0]
                elif name == "onDelete" and a:
                    existing = col_def.setdefault("reference", {"ref_table": None, "ref_col": "id"})
                    existing["on_delete"] = str(a[0]).lower()
        table["columns"][col] = col_def
        if method == "boolean" and col_def["default"] == "0":
            col_def["default"] = "FALSE"
        elif method == "boolean" and col_def["default"] == "1":
            col_def["default"] = "TRUE"
        elif sql_type.startswith(("VARCHAR", "TEXT", "UUID", "DATE", "TIMESTAMP")) and col_def["default"] is not None:
            # Laravel/MySQL coerces numeric defaults into string/date columns; PostgreSQL needs matching SQL types.
            default = col_def["default"]
            if not default.startswith("'") and default not in ("CURRENT_TIMESTAMP", "CURRENT_DATE", "CURRENT_TIME", "NOW()"):
                col_def["default"] = "'" + default.replace("'", "''") + "'"
        if "reference" in col_def and col_def["reference"].get("ref_table"):
            ref = {"column": col, "ref_table": col_def["reference"]["ref_table"], "ref_col": col_def["reference"].get("ref_col", "id"), "on_delete": col_def["reference"].get("on_delete")}
            table["foreign_keys"].append(ref)

def parse_php(text: str) -> dict:
    text = _normalise(text)
    up_text = text.split("public function down", 1)[0]
    tables = {}
    pattern = re.compile(
        r"Schema::create\(\s*(?P<table>'[^']+'|\"[^\"]+\")\s*,\s*(?:static\s+)?function\s*\(\s*Blueprint\s+\$table\s*\)(?:\s+use\s*\([^)]*\))?\s*\{(?P<body>.*?)\n\s*\}\);",
        re.S,
    )
    for match in pattern.finditer(up_text):
        raw_name = match.group("table")
        name = raw_name[1:-1]
        table = _new_table(name)
        _parse_blueprint_body(table, match.group("body"))
        tables[name] = table
    alter_pattern = re.compile(
        r"Schema::table\(\s*(?P<table>'[^']+')\s*,\s*(?:static\s+)?function\s*\(\s*Blueprint\s+\$table\s*\)(?:\s+use\s*\([^)]*\))?\s*\{(?P<body>.*?)\n\s*\}\);",
        re.S,
    )
    for match in alter_pattern.finditer(up_text):
        name = match.group("table")[1:-1]
        table = tables.get(name)
        if table is None:
            table = _new_table(name)
            table["alter"] = True
            tables[name] = table
        _parse_blueprint_body(table, match.group("body"))
    return tables

def _column_sql(col: str, spec: dict, primary_key: list[str]) -> str:
    parts = [_pg_ident(col), spec["sql"]]
    if spec.get("primary") and len(primary_key) == 1:
        parts.append("PRIMARY KEY")
    elif not spec["nullable"]:
        parts.append("NOT NULL")
    if spec.get("default") is not None:
        parts.append(f"DEFAULT {spec['default']}")
    if spec.get("check"):
        parts.append(f"CHECK ({spec['check']})")
    return " ".join(parts)

def table_sql(table: dict) -> str:
    if table.get("alter"):
        name = _pg_ident(table["name"])
        return "".join(
            f"ALTER TABLE {name} ADD COLUMN IF NOT EXISTS {_column_sql(col, spec, table['primary_key'])};\n"
            for col, spec in table["columns"].items()
        )
    name = _pg_ident(table["name"])
    lines = []
    for col, spec in table["columns"].items():
        lines.append("    " + _column_sql(col, spec, table["primary_key"]))
    if len(table["primary_key"]) > 1:
        lines.append("    PRIMARY KEY (" + ", ".join(_pg_ident(c) for c in table["primary_key"]) + ")")
    for ref in table["foreign_keys"]:
        clause = f"    CONSTRAINT {table['name']}_{ref['column']}_foreign FOREIGN KEY ({_pg_ident(ref['column'])}) REFERENCES {_pg_ident(ref['ref_table'])}({_pg_ident(ref['ref_col'])})"
        if ref.get("on_delete"):
            clause += " ON DELETE " + ref["on_delete"].upper()
        lines.append(clause)
    body = ",\n".join(lines)
    extra = []
    for idx in table["indexes"]:
        cols = "_".join(idx["columns"])
        extra.append(f"CREATE INDEX IF NOT EXISTS {table['name']}_{cols}_index ON {name} ({', '.join(_pg_ident(c) for c in idx['columns'])});")
    for idx in table["uniques"]:
        cols = "_".join(idx["columns"])
        extra.append(f"CREATE UNIQUE INDEX IF NOT EXISTS {table['name']}_{cols}_unique ON {name} ({', '.join(_pg_ident(c) for c in idx['columns'])});")
    return f"CREATE TABLE IF NOT EXISTS {name} (\n{body}\n);\n" + ("\n".join(extra) + "\n" if extra else "")

def down_sql(tables: dict) -> str:
    out = []
    for name in reversed(list(tables)):
        table = tables[name]
        if table.get("alter"):
            out.extend(
                f"ALTER TABLE {_pg_ident(name)} DROP COLUMN IF EXISTS {_pg_ident(col)};\n"
                for col in table["columns"]
            )
        else:
            out.append(f"DROP TABLE IF EXISTS {_pg_ident(name)};\n")
    return "".join(out)

def _mysql_type(sql_type: str) -> str:
    if sql_type == "BIGSERIAL":
        return "BIGINT NOT NULL AUTO_INCREMENT"
    if sql_type.startswith("VARCHAR("):
        return sql_type
    if sql_type == "INTEGER":
        return "INT"
    if sql_type == "SMALLINT":
        return "SMALLINT"
    if sql_type == "BOOLEAN":
        return "TINYINT(1)"
    if sql_type.startswith("NUMERIC("):
        return sql_type.replace("NUMERIC", "DECIMAL", 1)
    if sql_type == "DOUBLE PRECISION":
        return "DOUBLE"
    if sql_type == "TIMESTAMP(0) WITHOUT TIME ZONE":
        return "TIMESTAMP"
    if sql_type == "JSONB":
        return "JSON"
    if sql_type == "UUID":
        return "CHAR(36)"
    return sql_type

def _mysql_default(default: str) -> str:
    if default == "TRUE":
        return "1"
    if default == "FALSE":
        return "0"
    return default

def _mysql_column_sql(col: str, spec: dict, primary_key: list[str]) -> str:
    parts = [f"`{col}`", _mysql_type(spec["sql"])]
    if spec.get("primary") and len(primary_key) == 1:
        parts.append("PRIMARY KEY")
    elif not spec["nullable"]:
        parts.append("NOT NULL")
    elif spec["sql"] != "BIGSERIAL":
        parts.append("NULL")
    if spec.get("default") is not None:
        parts.append(f"DEFAULT {_mysql_default(spec['default'])}")
    if spec.get("check"):
        parts.append(f"CHECK ({spec['check']})")
    return " ".join(parts)

def mysql_table_sql(table: dict) -> str:
    name = table["name"]
    if table.get("alter"):
        return "".join(
            f"ALTER TABLE `{name}` ADD COLUMN {_mysql_column_sql(col, spec, table['primary_key'])};\n"
            for col, spec in table["columns"].items()
        )
    lines = []
    for col, spec in table["columns"].items():
        lines.append("    " + _mysql_column_sql(col, spec, table["primary_key"]))
    if len(table["primary_key"]) > 1:
        lines.append("    PRIMARY KEY (" + ", ".join(f"`{c}`" for c in table["primary_key"]) + ")")
    for ref in table["foreign_keys"]:
        clause = f"    CONSTRAINT `{name}_{ref['column']}_foreign` FOREIGN KEY (`{ref['column']}`) REFERENCES `{ref['ref_table']}`(`{ref['ref_col']}`)"
        if ref.get("on_delete"):
            clause += " ON DELETE " + ref["on_delete"].upper()
        lines.append(clause)
    for idx in table["uniques"]:
        lines.append("    UNIQUE KEY `" + name + "_" + "_".join(idx["columns"]) + "_unique` (" + ", ".join(f"`{c}`" for c in idx["columns"]) + ")")
    for idx in table["indexes"]:
        lines.append("    KEY `" + name + "_" + "_".join(idx["columns"]) + "_index` (" + ", ".join(f"`{c}`" for c in idx["columns"]) + ")")
    body = ",\n".join(lines)
    return f"CREATE TABLE IF NOT EXISTS `{name}` (\n{body}\n);\n"

def mysql_down_sql(tables: dict) -> str:
    out = []
    for name in reversed(list(tables)):
        table = tables[name]
        if table.get("alter"):
            out.extend(
                f"ALTER TABLE `{name}` DROP COLUMN `{col}`;\n"
                for col in table["columns"]
            )
        else:
            out.append(f"DROP TABLE IF EXISTS `{name}`;\n")
    return "".join(out)

def expected_schema(tables: dict) -> dict:
    out = {}
    for name, table in tables.items():
        out[name] = {
            "columns": {
                col: {"data_type": spec["data_type"], "nullable": bool(spec["nullable"])}
                for col, spec in table["columns"].items()
            },
            "primary_key": sorted(set(table["primary_key"])),
            "foreign_keys": sorted(
                f"{name}.{ref['column']}->{ref['ref_table']}.{ref['ref_col']}:{(ref.get('on_delete') or 'no_action').replace(' ', '_')}"
                for ref in table["foreign_keys"]
            ),
            "indexes": sorted(
                [f"{name}:{'_'.join(i['columns'])}:unique" for i in table["uniques"]]
                + [f"{name}:{'_'.join(i['columns'])}:index" for i in table["indexes"]]
            ),
        }
    return out

def _toml_quote(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'

def convert_sources(sources, source_root, out_dir, manifest_path, expected_path, source_map_path, first_version=20261228000001):
    out_dir.mkdir(parents=True, exist_ok=True)
    expected_path.parent.mkdir(parents=True, exist_ok=True)
    source_map_path.parent.mkdir(parents=True, exist_ok=True)
    manifest_entries, source_map_entries, expected_all = [], [], {}
    for index, source in enumerate(sources):
        text = Path(source).read_text(encoding="utf-8")
        tables = parse_php(text)
        if not tables:
            continue
        version = first_version + len(manifest_entries)
        stem = re.sub(r"[^a-zA-Z0-9_]+", "_", Path(source).stem).strip("_")
        base = f"{version}_{stem}"
        up_name, down_name = f"{base}.up.sql", f"{base}.down.sql"
        mysql_up_name, mysql_down_name = f"{base}.mysql.up.sql", f"{base}.mysql.down.sql"
        try:
            source_label = Path(source).resolve().relative_to(Path(source_root).resolve()).as_posix()
        except ValueError:
            source_label = Path(source).as_posix()
        (out_dir / up_name).write_text("-- Generated from " + source_label + "\n" + "".join(table_sql(t) for t in tables.values()), encoding="utf-8")
        (out_dir / down_name).write_text("-- Reverse of " + base + "\n" + down_sql(tables), encoding="utf-8")
        (out_dir / mysql_up_name).write_text("-- Generated from " + source_label + "\n" + "".join(mysql_table_sql(t) for t in tables.values()), encoding="utf-8")
        (out_dir / mysql_down_name).write_text("-- Reverse of " + base + "\n" + mysql_down_sql(tables), encoding="utf-8")
        manifest_entries.append({"name": base, "up": up_name, "down": down_name, "source": source_label, "tables": list(tables)})
        for table_name, table in tables.items():
            schema = expected_schema({table_name: table})[table_name]
            if table.get("alter") and table_name in expected_all:
                expected_all[table_name]["columns"].update(schema["columns"])
            elif table.get("alter"):
                expected_all[table_name] = schema
            else:
                expected_all[table_name] = schema
    manifest_lines = ["schema_version = 1", "", "[allowlist_irreversible]", 'owner = "application"', "migrations = [", "]", ""]
    generated_names = {entry["name"] for entry in manifest_entries}
    for entry in manifest_entries:
        manifest_lines += [
            "[[migration]]",
            f"name = {_toml_quote(entry['name'])}",
            f"up = {_toml_quote(entry['up'])}",
            f"down = {_toml_quote(entry['down'])}",
            f"mysql_up = {_toml_quote(entry['up'].replace('.up.sql', '.mysql.up.sql'))}",
            f"mysql_down = {_toml_quote(entry['down'].replace('.down.sql', '.mysql.down.sql'))}",
            "",
        ]
    # Preserve hand-authored pairs already registered in the manifest (for
    # example additive compatibility/RLS migrations) across regeneration.
    if manifest_path.is_file():
        for block in re.split(r"(?=\[\[migration\]\])", manifest_path.read_text(encoding="utf-8")):
            match = re.search(r'^\s*name\s*=\s*"([^"]+)"', block, re.M)
            if not match or match.group(1) in generated_names:
                continue
            up_match = re.search(r'^\s*up\s*=\s*"([^"]+)"', block, re.M)
            if not up_match or not (out_dir / up_match.group(1)).is_file():
                continue
            manifest_lines.extend(line for line in block.strip().splitlines())
            manifest_lines.append("")
    manifest_path.write_text("\n".join(manifest_lines), encoding="utf-8")
    expected_path.write_text(json.dumps({"tables": expected_all}, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    map_lines = ["# Generated by tools/laravel_to_eghil.py", ""]
    for entry in manifest_entries:
        map_lines += ["[[migration]]", f"target = {_toml_quote(entry['name'])}", f"source = {_toml_quote(entry['source'])}", f"tables = [{', '.join(_toml_quote(t) for t in entry['tables'])}]", ""]
    source_map_path.write_text("\n".join(map_lines), encoding="utf-8")

def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source-root", required=True, type=Path)
    parser.add_argument("--sources-file", required=True, type=Path)
    parser.add_argument("--migrations-dir", required=True, type=Path)
    parser.add_argument("--manifest", required=True, type=Path)
    parser.add_argument("--expected", required=True, type=Path)
    parser.add_argument("--source-map", required=True, type=Path)
    args = parser.parse_args()
    relative_sources = [line.strip() for line in args.sources_file.read_text(encoding="utf-8").splitlines() if line.strip() and not line.startswith("#")]
    sources = [args.source_root / rel for rel in relative_sources]
    missing = [str(p) for p in sources if not p.is_file()]
    if missing:
        raise SystemExit("missing source migrations:\n" + "\n".join(missing))
    convert_sources(sources, args.source_root, args.migrations_dir, args.manifest, args.expected, args.source_map)

if __name__ == "__main__":
    main()
