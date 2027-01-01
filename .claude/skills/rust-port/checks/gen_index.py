#!/usr/bin/env python3
"""Generate SKILL.md's rule index (the `## Index` section, which runs to EOF) and its counts.

Single source of truth: each rule file's `# id` header, its `> summary` line, and
the ordered CATEGORIES config below (prefix -> title + impact). Rule order within a
category is preserved from the current SKILL.md and any new rules are appended.

Also kept in sync: the "Current for nightly-YYYY-MM-DD" date in SKILL.md, read from
checks/rust-toolchain.toml, which must match the pin of the repository. The Rust
version after the date is written by hand.

  python3 checks/gen_index.py            rewrite SKILL.md
  python3 checks/gen_index.py --check    exit 1 if it is out of date
"""
import re, sys, pathlib

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent
RULES = ROOT / "rules"
SKILL = ROOT / "SKILL.md"
TOOLCHAIN = HERE / "rust-toolchain.toml"
REPO_TOOLCHAIN = ROOT.parents[2] / "rust-toolchain.toml"

def channel(path):
    m = re.search(r'channel\s*=\s*"(nightly-\d{4}-\d\d-\d\d)"', path.read_text(encoding="utf-8"))
    if not m:
        raise SystemExit(f"{path}: no dated nightly")
    return m.group(1)

def nightly():
    ours, repo = channel(TOOLCHAIN), channel(REPO_TOOLCHAIN)
    if ours != repo:
        raise SystemExit(f"checks use {ours}, but the repository is pinned to {repo}")
    return ours

# (prefix, title, impact) in display order
CATEGORIES = [
    ("own-",    "Ownership & Borrowing",     "CRITICAL"),
    ("err-",    "Error Handling",            "CRITICAL"),
    ("mem-",    "Memory Optimization",       "CRITICAL"),
    ("unsafe-", "Unsafe Code",               "CRITICAL"),
    ("api-",    "API Design",                "HIGH"),
    ("conc-",   "Concurrency",               "HIGH"),
    ("opt-",    "Compiler Optimization",     "HIGH"),
    ("num-",    "Numeric & Arithmetic Safety", "HIGH"),
    ("type-",   "Type Safety",               "MEDIUM"),
    ("trait-",  "Trait & Generics Design",   "MEDIUM"),
    ("conv-",   "Conversions",               "MEDIUM"),
    ("const-",  "Const & Compile-Time",      "MEDIUM"),
    ("serde-",  "Serde",                     "MEDIUM"),
    ("pat-",    "Pattern Matching",          "MEDIUM"),
    ("macro-",  "Macros",                    "MEDIUM"),
    ("closure-","Closures",                  "MEDIUM"),
    ("coll-",   "Collections",               "MEDIUM"),
    ("name-",   "Naming Conventions",        "MEDIUM"),
    ("test-",   "Testing",                   "MEDIUM"),
    ("doc-",    "Documentation",             "MEDIUM"),
    ("obs-",    "Observability",             "MEDIUM"),
    ("perf-",   "Performance Patterns",      "MEDIUM"),
    ("proj-",   "Project Structure",         "LOW"),
    ("lint-",   "Clippy & Linting",          "LOW"),
    ("anti-",   "Anti-patterns",             "REFERENCE"),
]

# Anti-patterns section: common mistakes, each pointing at the rule that fixes it.
# The fixes live in their home categories (one source of truth per meaning);
# this list is the symptom -> rule lookup a reviewer scans. Real `anti-` rule
# files, for mistakes with no other home, are listed above the lookup.
ANTI_LOOKUP = [
    ("`.unwrap()` in production code", ["err-no-unwrap-prod"]),
    ("`expect()` on a recoverable error", ["err-expect-bugs-only"]),
    ("Panicking on expected failures", ["err-result-over-panic"]),
    ("`.clone()` to quiet the borrow checker", ["own-borrow-over-clone"]),
    ("`&String` / `&Vec<T>` parameters", ["own-slice-over-vec"]),
    ("Index loops where an iterator fits", ["perf-iter-over-index"]),
    ("Collecting between iterator steps", ["perf-collect-once"]),
    ("`format!` in a hot path", ["mem-write-over-format", "mem-avoid-format"]),
    ("Optimizing without a profile", ["perf-profile-first"]),
    ("Strings where an enum or newtype fits", ["type-no-stringly"]),
    ("`Box<dyn Trait>` where `impl Trait` works", ["trait-dyn-vs-generic"]),
]

def prefix_of(rule_id):
    return rule_id.split("-", 1)[0] + "-"

def summary_of(path):
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("> "):
            return line[2:].strip()
    raise SystemExit(f"{path.name}: no '> summary' line")

def build():
    ids = sorted(p.stem for p in RULES.glob("*.md"))
    by_prefix = {}
    for rid in ids:
        by_prefix.setdefault(prefix_of(rid), []).append(rid)

    known = {p for p, _, _ in CATEGORIES}
    stray = sorted(set(by_prefix) - known)
    if stray:
        raise SystemExit(f"rules with unknown prefix (add to CATEGORIES): {stray}")

    # preserve existing Quick Reference order; append new rules (sorted)
    existing = []
    seen = set()
    for m in re.finditer(r'rules/([a-z0-9-]+)\.md', SKILL.read_text(encoding="utf-8")):
        if m.group(1) not in seen:
            seen.add(m.group(1)); existing.append(m.group(1))

    qr_sections = []
    total = 0
    for i, (prefix, title, impact) in enumerate(CATEGORIES, 1):
        rules = by_prefix.get(prefix, [])
        ordered = [r for r in existing if r in rules] + sorted(r for r in rules if r not in existing)
        total += len(ordered)
        lines = [f"### {i}. {title} ({impact})", ""]
        for rid in ordered:
            lines.append(f"- [`{rid}`](rules/{rid}.md) - {summary_of(RULES / f'{rid}.md')}")
        if prefix == "anti-":
            if ordered:
                lines.append("")
            lines += ["Common mistakes and the rule that fixes each:", "",
                      "| Symptom | Fix |", "|---------|-----|"]
            for symptom, fixes in ANTI_LOOKUP:
                for rid in fixes:
                    if not (RULES / f"{rid}.md").exists():
                        raise SystemExit(f"ANTI_LOOKUP: rules/{rid}.md does not exist")
                links = ", ".join(f"[`{rid}`](rules/{rid}.md)" for rid in fixes)
                lines.append(f"| {symptom} | {links} |")
        qr_sections.append("\n".join(lines))

    quickref = "\n\n".join(qr_sections)
    return quickref, total, len(CATEGORIES)

def render_skill(text, quickref, total, ncat):
    head, sep, _ = text.partition("\n## Index\n")
    if not sep:
        raise SystemExit("SKILL.md: no '## Index' section")
    text = head + sep + "\n" + quickref + "\n"
    text = re.sub(r"\d+ rules across \d+ categories", f"{total} rules across {ncat} categories", text)
    text = re.sub(r"Current for nightly-[\d-]+", f"Current for {nightly()}", text)
    return text

def main():
    quickref, total, ncat = build()
    skill_new = render_skill(SKILL.read_text(encoding="utf-8"), quickref, total, ncat)

    if "--check" in sys.argv:
        stale = []
        if skill_new != SKILL.read_text(encoding="utf-8"): stale.append("SKILL.md")
        if stale:
            print(f"OUT OF DATE: {', '.join(stale)} — run `python3 checks/gen_index.py`")
            sys.exit(1)
        print(f"OK: index up to date ({total} rules, {ncat} categories)")
        return

    SKILL.write_text(skill_new, encoding="utf-8")
    print(f"wrote index: {total} rules across {ncat} categories")

if __name__ == "__main__":
    main()
