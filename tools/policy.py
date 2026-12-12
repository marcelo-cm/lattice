# /// script
# requires-python = ">=3.11"
# dependencies = ["tree-sitter==0.25.2", "tree-sitter-rust==0.24.0"]
# ///
"""Keep the workspace dependency policy and product vocabulary in sync."""
import argparse
import json
import re
import subprocess
import tomllib
from graphlib import TopologicalSorter
from pathlib import Path

import tree_sitter_rust
from tree_sitter import Language, Parser

POLICY = tomllib.loads(Path("tools/policy.toml").read_text())
PARSER = Parser(Language(tree_sitter_rust.language()))
CORE = Path("crates/core/src")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def boundary(owner, actual, allowed):
    extra = set(actual) - set(allowed)
    require(not extra, f"{owner} cannot depend on {sorted(extra)}. See tools/policy.toml")


def packages():
    data = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"
    ]))
    rules = POLICY["dependencies"]
    require({p["name"] for p in data["packages"]} == set(rules), "Update workspace policy")
    for package in data["packages"]:
        name = package["name"]
        manifest = tomllib.loads(Path(package["manifest_path"]).read_text())
        require(manifest.get("lints", {}).get("workspace") is True, f"{name} must inherit lints")
        boundary(name, [d["name"] for d in package["dependencies"]], rules[name])


def walk(node):
    yield node
    for child in node.named_children:
        yield from walk(child)


def text(node):
    return node.text.decode()


def inspect(module, code, terms):
    tree = PARSER.parse(code)
    require(not tree.root_node.has_error, f"Cannot parse {module}.rs")
    for node in walk(tree.root_node):
        if node.type in ("crate", "super") and node.parent.type != "visibility_modifier":
            # Require explicit module paths. Do not let aliases or grouped roots hide an edge.
            parent = node.parent
            if parent.type == "scoped_use_list":
                raise ValueError(f"{module}: split grouped root imports into module paths")
            name = parent.child_by_field_name("name")
            require(name is not None, f"{module}: use an explicit module path")
            target = text(name).removeprefix("r#")
            if target != module:
                boundary(module, [target], POLICY["imports"][module])
        if node.type not in ("struct_item", "enum_item", "type_item", "union_item", "trait_item"):
            continue
        if not any(c.type == "visibility_modifier" and text(c) == "pub" for c in node.children):
            continue
        name = text(node.child_by_field_name("name"))
        require(name in POLICY["types"][module], f"Undeclared domain type {module}::{name}")
        require(name not in terms, f"Duplicate glossary entry {name}")
        previous = node.prev_named_sibling
        while previous is not None and previous.type == "attribute_item":
            previous = previous.prev_named_sibling
        lines = []
        while previous is not None and text(previous).startswith("///"):
            lines.append(text(previous)[3:].strip())
            previous = previous.prev_named_sibling
        meaning = " ".join(reversed(lines)).strip()
        require(meaning and "|" not in meaning, f"Document {name} with /// above its attributes")
        terms[name] = (module, meaning)


def glossary():
    modules = POLICY["imports"]
    list(TopologicalSorter(modules).static_order())
    require(set(modules) == set(POLICY["types"]), "Check module owners in tools/policy.toml")
    terms = {k: ("", v) for k, v in POLICY["concepts"].items()}
    for path in sorted(CORE.rglob("*.rs")):
        relative = path.relative_to(CORE)
        if str(relative) == "lib.rs":
            require(all(n.type in ("line_comment", "inner_attribute_item", "mod_item")
                        and n.child_by_field_name("body") is None
                        for n in PARSER.parse(path.read_bytes()).root_node.named_children),
                    "Core lib.rs should only declare modules")
            continue
        module = relative.parts[0].removesuffix(".rs")
        require(module in modules, f"Define boundaries for {module}")
        inspect(module, path.read_bytes(), terms)
    for module, names in POLICY["types"].items():
        require(len(names) == len(set(names)), f"Duplicate type in {module}")
        for name in names:
            require(terms.get(name, (None,))[0] == module, f"Stale owner for {name}")
    lines = ["# Product glossary", "", "[Documentation](../README.md) · [Problem](PROBLEM.md)", "",
             "Generated from core Rust docs and `tools/policy.toml`. Run `just glossary` to refresh.", "",
             "| Term | Owner | Meaning |", "| --- | --- | --- |"]
    for name, (module, meaning) in sorted(terms.items()):
        owner = f"[{module}](../../crates/core/src/{module}.rs)" if module else "Product"
        lines.append(f"| {name} | {owner} | {meaning} |")
    return "\n".join(lines) + "\n"


def rejection_examples():
    for action, expected in [
        (lambda: boundary("core", ["rusqlite"], POLICY["dependencies"]["lattice-core"]), "rusqlite"),
        (lambda: inspect("taste", b"use crate::graph::Node;", {}), "graph"),
        (lambda: inspect("track", b"pub struct Unknown;", {}), "Undeclared"),
        (lambda: inspect("track", b"pub struct Track;", {"Track": None}), "Duplicate"),
    ]:
        try:
            action()
        except ValueError as error:
            require(expected in str(error), str(error))
        else:
            raise ValueError(f"Policy failed to reject example for {expected}")


def commands():
    help_text = subprocess.check_output(["target/debug/lattice", "--help"], text=True)
    require("Usage: lattice" in help_text, "Missing CLI usage")
    actual = set(re.findall(r"^  ([a-z][a-z-]*)\s+", help_text, re.M)) - {"help"}
    roadmap = Path("docs/product/ROADMAP.md").read_text()
    documented = re.findall(r"^\| `([a-z-]+)` \|", roadmap, re.M)
    require(sorted(actual) == sorted(documented),
            f"Update the shipped commands in ROADMAP.md to match {sorted(actual)}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    path = Path("docs/product/GLOSSARY.md")
    parser.add_argument("--commands", action="store_true")
    args = parser.parse_args()
    if args.commands:
        commands()
    elif args.write:
        path.write_text(glossary())
    else:
        packages()
        rejection_examples()
        require(path.read_text() == glossary(), "Glossary drift. Run just glossary")

