# Using the Chronos vault

Open **this `docs` directory** with Obsidian's “Open folder as vault” action. No
community plugin is required. The notes also render as ordinary Markdown on GitHub.
Start at [00-home.md](00-home.md).

## Conventions

Use one concept or decision per note and descriptive lowercase filenames. Standard
relative Markdown links are the default; avoid absolute local paths and Obsidian-only
embeds. Mermaid is used for diagrams. Link to source code with relative paths that
leave `docs`; these remain usable on GitHub even if Obsidian opens them externally.

Every knowledge note has YAML frontmatter: `title`, `type`, `status`, `created`,
`updated`, `tags`. Dates use `YYYY-MM-DD`. Templates show the intended fields.

| Status | Meaning |
|---|---|
| accepted | Current agreed design or reference, not execution evidence |
| implemented | Code exists; consult status evidence for whether it was run |
| verified | A documented check actually ran with results |
| planned | Future work; no implementation/result claim |
| open | Unresolved question or proposed decision |
| superseded | Historical decision replaced by a linked ADR |

Experiments additionally separate planned method from actual observations and attach
revision/environment/command evidence. A `verified` note covers only its explicit
claims. Update notes together with code; do not erase earlier journal entries or
experiment failures.

## Structure

- `01-project`: scope, setup, roadmap, status, and provenance.
- `02-architecture`: boundaries, domain model, engine contract, and tests.
- `03-java-oop`: principles mapped to concrete code and oral explanations.
- `04-distributed-systems`: model, Raft stages, invariants, and limitations.
- `05-decisions`: numbered architecture decision records and index.
- `06-experiments`: methods and results with honest evidence status.
- `07-journal`: dated development record.
- `08-research`: primary sources, glossary, and open questions.
- `09-diagrams`: current UML and future interaction diagrams.
- `10-presentation`: demonstration plan and defense questions.
- `90-templates`: reusable notes.
- `99-claude`: initialization prompt, workflow, backlog, and handoff.

Shared core-plugin/template settings are committed. Workspace layout, plugin code,
cache, personal appearance, and credentials are ignored. Do not commit personal notes
or enable automatic Git sync without reviewing what it will publish.
