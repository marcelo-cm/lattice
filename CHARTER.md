# Lattice charter

Build Lattice so a new contributor or agent can make a safe change without knowing the conversation that led to it. Make the correct path the easiest one.

## Give each decision one owner

An import and a manual correction must agree on what identifies a track. Both call the same matching rules. Generate shared definitions and reference material from their owner where practical. Keep the dependency direction visible in the [architecture](docs/architecture/README.md).

## Use words that describe what we know

Use the [glossary](docs/product/GLOSSARY.md) across commands, code and documentation. If an agent adds a planned set, the DJ's play count must stay unchanged.

## Explain every connection

Keep observations, DJ decisions, guesses and computed scores distinct. Preserve the source, uncertainty and correction history behind each claim. An unknown track between A and B breaks the chain. Removing it from a display must never invent an observed A → B transition.

## Make preferences inspectable

A DJ can favor familiar transitions for a performance and unfamiliar ones for practice. The same evidence should support both requests. A change in preference must never rewrite history.

## Keep the DJ in control

A DJ and an agent should be able to inspect and correct the same data. Repeating an import must be safe. Closing Lattice during a set should leave Serato playing and the music library untouched.

## Enforce what matters

Put each guarantee where it can be enforced for every caller. Prefer types that exclude invalid states, database constraints for stored facts, validation at input boundaries and lints for dependency rules. Use a small end-to-end scenario when the guarantee spans layers.

When a failure exposes a repeatable mistake, fix the cause and show an example the guard rejects. For instance, rehearsing A → B ten times in one session should preserve ten attempts and contribute at most one promotion. A failed check should explain what broke and where to fix it.

## Keep room for judgment

Automate rules with a clear right answer. Leave musical taste and ambiguous identity matches open to review. When a rule blocks a legitimate use, revisit the rule at its owner and update the example that explains it. Keep this charter focused on why the rules exist.
