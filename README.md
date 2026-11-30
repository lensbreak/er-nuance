<!-- PROJECT LOGO -->
<br />
<div align="center">
  <a href="https://github.com/smartnuance/er-nuance">
    <img src="assets/logo.png" alt="Logo" width="80" height="80">
  </a>

  <h3 align="center">ER Nuance</h3>

  <p align="center">
    Navigate and diff large Mermaid ER diagrams
    <br />
    <br />
    <a href="https://er.smartnuance.com"><strong>Open in browser</strong></a>
    ·
    <a href="#install"><strong>Install</strong></a>
    ·
    <a href="#diff-mode">Diff mode</a>
    ·
    <a href="https://github.com/smartnuance/er-nuance/issues">Report a bug</a>
  </p>
</div>

![Navigating the commerce example: Orders expanded, ORDER with fields and description, #append-only highlighted](docs/screenshots/navigator.png)

A desktop viewer for navigating large ER diagrams written in Mermaid `erDiagram` syntax.
Built with Rust + egui/eframe 0.36.

It opens on a high-level view: groups are shown as stacked boxes listing their entities, and
entities show only their names. Relationships attach to whatever is visible. A relationship to
an entity inside a collapsed group is drawn to the group box, and several relationships between
the same two boxes become one line labelled "n relations" (hover to see each one). Expanding a
group reveals its entities in place, and the boxes around it move aside. Collapsing the group
puts them back.

```sh
ernuance path/to/schema.mmd   # or .md with ```mermaid blocks
ernuance                      # then File → Open, drag & drop, Paste diagram, or "Load example"
```

On macOS the menus live in the system menu bar; elsewhere they are drawn in the window.

The file is reloaded automatically when it changes. The positions and open/closed state are
saved next to it as `<file>.layout.json`.

## Install

**Prebuilt binaries** (macOS, Linux, Windows) are attached to each
[release](https://github.com/smartnuance/er-nuance/releases). Or use the installer:

```sh
# macOS / Linux
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/smartnuance/er-nuance/releases/latest/download/er-nuance-installer.sh | sh
```

```powershell
# Windows
powershell -ExecutionPolicy Bypass -c "irm https://github.com/smartnuance/er-nuance/releases/latest/download/er-nuance-installer.ps1 | iex"
```

**From source** with Rust 1.85 or newer:

```sh
cargo install --git https://github.com/smartnuance/er-nuance --locked
```

On Linux, building needs a C compiler and the windowing libraries, e.g. on Debian/Ubuntu:

```sh
sudo apt install build-essential libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

No `git` binary, libgit2 or GTK is needed at runtime.

## Web version

ER Nuance also runs in the browser at **[er.smartnuance.com](https://er.smartnuance.com)**. Open,
drop or paste a diagram, or compare two files; everything happens in your browser and nothing is
uploaded. Layouts are remembered in the browser per file name. Git comparisons, reload and file
watching are desktop-only.

Run it locally with `cargo make web-serve` (needs `rustup target add wasm32-unknown-unknown` and
[trunk](https://trunkrs.dev)).

### Deploying

The image is a static nginx site (`Dockerfile`), the manifests are in `k8s/`.

1. `cargo make web-push` builds `ghcr.io/smartnuance/er-nuance:<version>` (linux/amd64) and pushes it.
   The ghcr package is public, so the cluster needs no pull secret.
2. `cargo make web-deploy` sets that version in `k8s/deployment.yaml` and applies `k8s/` to the
   `contentnuance` cluster.

One-time: a DNS A record for `er.smartnuance.com` pointing at the cluster's ingress load balancer.
cert-manager issues the TLS certificate on first deploy.

## Groups

Mermaid has no grouping syntax, so groups are declared in comments. Mermaid ignores these lines, so
the file still renders anywhere else:

```mermaid
erDiagram
    %% group Billing: INVOICE, INVOICE_LINE, PAYMENT
    %% group "Product catalog": PRODUCT, CATEGORY
    INVOICE ||--|{ INVOICE_LINE : contains
```

Entities can carry a description the same way. Write one line per paragraph. `*italic*`,
`**strong**` and `` `code` `` are rendered:

```
%% describe INVOICE: What the customer is billed. Re-issued, never edited.
```

Descriptions always appear in the hover tooltip and the details panel. Press **D** (or use the
Descriptions menu) to also show them inside the entity boxes. They are hidden automatically
below about 50% zoom, so the overview stays clean.

`#TAG` words in a describe line become tags (letters, digits, `_` and `-`; `C#` or `#3` are
not tags). They are taken out of the text and shown as colored chips after the entity name;
collapsed groups show one dot per tag among their members:

```
%% describe SUBSCRIPTION: #CONSUMER A consumer of the event log.
```

All tags are listed at the bottom of the left panel. Click a tag to highlight it (its chips are
filled in), double-click it to expand only the groups that contain it. Searching for `#name` finds
tagged entities.

When fields are shown, an attribute comment that is an option list (`string status "open | done |
dismissed"`) is printed under the attribute's type. Other comments appear when you hover the field.

If a file has no group lines, it is grouped automatically by relationship clusters (Louvain).
The **Grouping** menu switches between *from file*, *by name prefix* (`billing_invoice`,
`BillingInvoice`), *by clusters*, and *none*.

## Business rules

![Business rules: PAYMENT with its lifecycle and the rules that reach it, one of them open; the left panel lists every rule, chips count the rules of each entity](docs/screenshots/rules.png)

Rules live in the same file, next to the model they are about, again in comment lines:

```mermaid
erDiagram
    PAYMENT ||--o{ REFUND : "refunded by"
    PAYMENT {
        decimal amount
        string status "pending | authorized | captured"
    }
    REFUND {
        decimal amount
    }
    LOYALTY_ACCOUNT {
        int points
        string tier
    }
    %% rule refund_cap invariant on PAYMENT.amount: The sum of `REFUND.amount` over the refunds of a payment never exceeds `PAYMENT.amount`.
    %% rule refund_cap why: Card schemes reject over-refunds.
    %% rule refund_cap rejects: payment 100.00; refunds 60.00 and 40.01
    %% lifecycle PAYMENT.status: [*] --> pending --> authorized --> captured
    %% rule loyalty_tier decision on LOYALTY_ACCOUNT.tier, LOYALTY_ACCOUNT.points: The tier follows from the points balance.
    %% rule loyalty_tier case: points<1000 => tier=bronze
    %% rule loyalty_tier case: points>=1000 => tier=silver
```

- A rule has an id, a kind (`definition`, `access`, `decision`, `derivation`, `reaction`,
  `transition` or `invariant`) and says what it is `on`: entities, fields, one `#tag` (every entity
  carrying it) or one `group`. Without `on` it is about the whole model. The statement is one
  sentence; a backticked `ENTITY.field` in it is a mention and is checked like a target.
- `why`, `accepts`, `rejects` and `example` lines add the reason and concrete cases. `case` lines
  form the table of a `decision`; `lifecycle` lines say which status may follow which.
- The left panel lists the rules, each with a dot in the color of its kind. Clicking one outlines
  everything it reaches on the canvas and shows it in full in the details panel, a double-click
  opens exactly the groups holding it. With nothing selected, the details panel lists the rules
  about the whole model.
- In a model with rules, the details panel of an entity has three tabs: *Fields*, *Rules* and
  *Relationships*. *Rules* lists the rules that reach the entity (filed on it, mentioning it,
  through a tag or through its group) as rows that open. Closed, a row is the id, the kind and the beginning of the statement,
  so that many rules can be looked over. A click opens it: the statement, what it is on, why, the
  cases it accepts and rejects, or the table of a decision. *open all* and *close all* do that for
  the whole list, and a chip per kind shows that kind alone. A lifecycle is drawn above the rules:
  per state, the states that may follow it.
- On the canvas a `§3` chip counts the rules of an entity and a `§` marks each field a rule names
  (in the list of fields, a click on the mark leads to the rules). Search and the command palette
  find rules by id, kind, statement and tag.
- Rules are checked against the model on every load: an unknown entity, field, tag or option, a
  state that cannot be reached, cases that overlap or leave a gap, a line that cannot be read. The
  left panel lists the issues and the status bar counts them. **N** / **Shift+N** step through
  them: to the entity, on its *Rules* tab, where the rule with the issue is open and says what is
  wrong. A dot on the tab says so from the other tabs.
- Renaming an entity or a field in the app rewrites the rule lines that name it. Deleting one
  leaves its rules in the file, where they are reported until they are changed. Rules themselves are
  written in the file, not in the app.

[docs/rules.md](docs/rules.md) is the reference: every line, every check, and how to write a good
statement. *Load example* shows rules on the commerce model.

### For scripts and coding agents

The same checks run without a window. A coding agent reads the rules before it implements, cites
them in what it writes, and a check says when model, rules and code have drifted apart:

```sh
ernuance context schema.mmd                  # the map: every entity and every rule in a line
ernuance context schema.mmd ORDER PAYMENT    # these entities, every rule that reaches them, their neighbours
ernuance check schema.mmd --deny-warnings    # FILE:LINE: error[code]: message; exit status 1 on findings
ernuance context schema.mmd --rule refund_cap  # one rule, read back: what it reaches and refers to
ernuance trace schema.mmd --in src --strict  # which code cites which rule; fails when nothing cites one
ernuance trace schema.mmd --in src --strict --since main  # asks only for rules added or changed since main,
                                             # and lists the code that cites a changed rule
ernuance export schema.mmd --format md       # the rulebook as Markdown; without --format, the model as JSON
ernuance guide                               # the reference, starting with the loop for coding agents
```

Code cites a rule in a comment: `-- rule:refund_cap` in the migration, `// rule:refund_cap` in the
code that enforces it and in its test. A rule that is written down but not built yet is tagged
`#draft`. Every command takes `-o FILE` and then writes UTF-8 itself; prefer it to `>` in Windows
PowerShell, which re-encodes what a program prints.

## Diff mode

![Diff mode: ORDER changed (field type, key, removed and added fields), GIFT_CARD added, CART_ITEM removed](docs/screenshots/diff.png)

Shows what changed between two versions of a diagram, on one merged canvas. Added entities,
fields and relationships are green, removed ones red (faded, struck through), changed ones amber.
A changed field shows `old → new` inline, and collapsed groups carry a `+2 −1 ~3` badge. The
left panel lists every change; **N** / **Shift+N** jump to the next / previous one. Where the
details panel has tabs (a model with [business rules](#business-rules)), a dot marks each tab in
which the selected entity differs, and a step lands on one of them.

```sh
ernuance diff old.mmd new.mmd              # two files
ernuance diff schema.mmd                   # HEAD → working tree (updates live as you edit)
ernuance diff schema.mmd main              # main → working tree
ernuance diff schema.mmd main..feature     # two commits
ernuance diff schema.mmd --staged          # HEAD → index
```

The comparison is structural: entities match by id, fields by name, relationships by their two
entities and label, rules by id, lifecycles by field. Reordering, whitespace and other comments
make no difference, and a renamed entity shows as removed + added. git is read through
[gitoxide](https://github.com/GitoxideLabs/gitoxide), so no `git` binary is needed.

Business rules are compared too. A rule that was added, removed or changed is listed with the
changes and says what changed (statement, targets, cases, …); the entities it names become changed
entities, while a rule about a tag, a group or the whole model is listed only. An entity that gains
or loses a tag or a group says which rules now apply to it. The issues shown are those of the new
version.

To use it for any git diff (branches, stashes, PR ranges), register it as a difftool once:

```sh
git config difftool.ernuance.cmd 'ernuance diff "$LOCAL" "$REMOTE"'
git difftool -t ernuance origin/main... -- schema.mmd
```

In the app, the **Compare** menu (and the command palette) offers *Compare with HEAD*, *Compare
with commit…* (the commits that touched the file) and *Compare with file…*. Diff mode uses the
file's saved layout but never writes it.

## Roadmaps

![Roadmap view: milestone columns, epic rows, tickets planned in v2.1 and open tickets floating on the right](docs/screenshots/roadmap.png)

The same app also shows **roadmaps**: tickets (stories, spikes, bugs, …) in epics, with
dependencies between them, planned into milestones. A roadmap is a Mermaid `flowchart`, so it still
renders as a plain diagram anywhere; the roadmap details are in `%%` lines:

```mermaid
flowchart LR
  %% milestone v1.11.0
  %% milestone v1.12.0
  subgraph editor["Editor"]
    slash["Slash commands"]
    tables["Markdown tables"]
    wysiwyg["WYSIWYG mode"]
  end
  slash -->|same syntax| tables
  wysiwyg -.- slash
  %% ticket slash: story #editor plan=v1.11.0 value=high complexity=low debt=lower
  %% ticket wysiwyg: story #editor plan=no
  %% risk editor: Conflicts with slash commands
  %% describe tables: The syntax is already defined.
```

- Epics are `subgraph`s, tickets are nodes. `a --> b` means *b needs a*; `a -.- b` means a and b
  conflict. `|label|` labels either.
- `plan=<milestone>` plans a ticket, `plan=no` means won't do; without it a ticket is undecided.
  `value`, `complexity` (`low`/`high`) and `debt` (`lower`/`higher`) rate it; `#tags` work as for ER.
- Time runs left to right: one column per milestone, then an open area. Planned tickets sit in their
  epic's row and milestone's column; open ones float (dashed border) and can be dragged.
- Won't-do tickets are muted, and so is everything that depends on them. Dependencies on later or
  undecided work are flagged in red / amber and listed under **Issues** (N / Shift+N).
- Select a milestone in the left panel to light up everything planned up to and including it.
  **O** highlights the open tickets. *Load roadmap example* shows `examples/roadmap.mmd`.

### Editing roadmaps

Edits are written straight into the file, so it stays the single source of truth; only the
`%% ticket`, `%% milestone` and single-edge lines are touched, everything else stays as it was.
Pasted diagrams, the example and the web version keep edits in memory (`•` in the window title)
until you *Save as…* (⌘S; a download in the browser).

- **Plan:** select a milestone and press **W**, use the right-click menu (*Will do in ▸*, *Won't do*,
  *Undecided*; on an epic it applies to all its tickets), the buttons in the details panel, or drag
  a ticket into another milestone's column (into the open area: undecided). Planning a ticket
  switches the tickets it conflicts with to won't do.
- **Rate:** value, complexity and debt buttons in the details panel.
- **Dependencies:** **Shift**-drag from the prerequisite to the dependent ticket; **Alt/Option**-drag
  adds a conflict. Click an edge to select it, double-click to edit its label, **Delete** to remove
  it. Edges written together with others on one line (`a --> b --> c`) are edited in the file.
- **Milestones:** *+ Add milestone*, rename (*Aa* or double-click), reorder (↑ ↓) and remove (×) in
  the left panel. Renaming updates every `plan=`; removing one that has tickets asks first.
- **Undo / redo:** ⌘Z / ⌘⇧Z (Ctrl+Z / Ctrl+Y); an edit and everything it triggered is one step.
  Undo is refused when the file was changed elsewhere in the meantime.

### Editing ER diagrams

The same rules apply: edits go straight into the file (or stay in memory until *Save as…*), only
the lines an edit is about are rewritten, and ⌘Z / ⌘⇧Z undo and redo.

- **Entities:** *Add entity…* (Edit menu or ⌘K), rename (*Aa* next to the name; every line that
  names it is updated and the box keeps its place) and *Delete entity…* in the details panel or
  the right-click menu. Entities only named by deleted relationships stay, as a line of their own.
- **Descriptions and tags:** *Edit description* in the details panel writes the `%% describe` lines.
- **Fields:** *+ Add field*, and per field ↑ ↓ (move), *Aa* (type, name, PK / FK / UK, comment) and
  × (delete). A field written on one line with its block's braces (`A { int x }`) is edited in the
  file.
- **Relationships:** **Shift**-drag from one entity to another adds one and opens its editor
  (cardinality of each end, dashed, label). Click an edge to select it, double-click (or *Aa* in the
  details panel) to edit, **Delete** to remove it.
- In a model with business rules the details panel has tabs: the fields and *Delete entity…* are on
  *Fields*, the relationships on *Relationships*.

## Navigation

| Key / mouse | Action |
|---|---|
| click, Tab, arrow keys | select (arrows jump to the nearest box in that direction) |
| Space, double-click | expand / collapse a group · show / hide an entity's fields |
| Enter | expand a group and select its main entity |
| Esc | go up: entity → its group → nothing |
| C / Backspace | collapse the selected or enclosing group |
| F | toggle fields of the selection (all members, for a group) |
| Shift+F | show / hide fields everywhere (each box keeps its own state for when they come back) |
| G / Shift+G | collapse / expand all groups |
| `.` or Z, 0 | center the selection, fit everything |
| ⌘K / Ctrl+K | command palette: type ahead over commands, settings, entities and rules; Space toggles settings, Enter runs |
| `/` or ⌘F | search entities, field names and rules; Enter jumps to the first match |
| D | show / hide descriptions in boxes (only when zoomed in) |
| P | hide / show both side panels |
| L | re-layout from scratch |
| N / Shift+N | diff mode: next / previous change · roadmap, rules: next / previous issue |
| O | roadmap: highlight open tickets |
| W | roadmap: will do in the selected milestone |
| Shift-drag / Alt-drag | roadmap: add a dependency / a conflict · ER: Shift adds a relationship |
| click / double-click edge, Delete | select / edit / remove it (editable diagrams) |
| ⌘Z / ⌘⇧Z, ⌘S | undo / redo an edit, save as… |
| drag box / background | move it (others make room) / pan |
| scroll, pinch or ⌘-scroll | pan, zoom |

Clicking a related entity in the right-hand panel jumps to it and expands its group if needed.

## Development

```sh
cargo test                               # parser, grouping, layout, scene tests
cargo test screenshots -- --ignored      # renders UI states to target/screenshots/*.png
cargo test readme_screenshots -- --ignored  # refreshes docs/screenshots/ for this README
cargo run --release -- path/to/schema.mmd
```

Releases are built by [dist](https://opensource.axo.dev/cargo-dist/) on GitHub Actions
(`.github/workflows/release.yml`): bump `version` in `Cargo.toml`, commit, then push a tag such as
`git tag v0.1.0 && git push --tags`. The workflow builds macOS (arm64, x86_64), Linux (x86_64,
arm64) and Windows binaries plus the installer scripts and publishes them as a GitHub release.
After changing `dist-workspace.toml`, run `dist generate` to update the workflow.

Code layout: `mermaid.rs` (parser) → `model.rs` → `grouping.rs` → `scene.rs` (view state,
geometry, visible edges) using `layout.rs` (box-aware force layout, overlap removal, compaction)
→ `canvas.rs` (painting) and `app.rs` (panels, input). Diff mode: `cli.rs` (arguments) and
`vcs.rs` (reading git via gix) feed `diff.rs`, which merges two parsed diagrams and marks changes.
Business rules: `rules.rs` (the rule lines, the checks, which rule reaches what) and `decision.rs`
(decision tables); `export.rs` and `trace.rs` print for the commands without a window.

## License

[MIT](LICENSE) © Simon Wehrli
