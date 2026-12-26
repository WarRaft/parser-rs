# parser-rs

Language-agnostic building blocks shared by the hand-written parsers
([jass-rs](../jass-rs), [zinc-rs](../zinc-rs), [lua-rs](../lua-rs),
[as-rs](../as-rs), [bni-rs](../bni-rs), [fdf-rs](../fdf-rs), slk-rs,
wts-rs, txt2-rs) and the binary-format crates (w3abdhqtu-rs, w3i-rs,
doo-rs …), whose consumer is the [wc3-rs](../wc3-rs) editor. This README
is the **design reference** for all of them: read "Principles" before
parser work and record design decisions here.

## At a glance

- **Code:** `src/` — one file per module (table under "Modules"), tests
  beside as `foo.test.rs`; `html_template.html` (the AST viewer).
- **Build / test:** `cargo test`, `cargo clippy --all-targets`. A change
  here must leave every language crate's HTML snapshots byte-identical
  unless intended.
- **Planned:** principle 14 (includes and macros: `expand.rs` started).

---

## Principles

### 1. Language crates contain only what's language-specific

A language crate has its active keyword set and `LexSpec`, its AST,
grammar, lint rules, AST → `Node` mapping, and semantic-token
classification. Everything else lives here and is reused: spans, the
lexer, literals, token stream, errors, diagnostics, tree renderers, the
HTML viewer and semantic-token encoding. If a second language would
need a copy of something, it belongs in `parser-rs`.

### 2. One vocabulary for all languages; dialects are sets

There is exactly one `TokenKind`, one `Kw` (every keyword of every
language) and one `Punct` (every operator of every language). A language,
or a dialect of one, doesn't define token types. It **selects** a subset:

```rust
const JASS: KwSet  = KwSet::of(&[Kw::Function, Kw::EndFunction, /* ... */]);
const VJASS: KwSet = JASS.union(KwSet::of(&[Kw::Library, Kw::Struct, /* ... */]));

const JASS_SPEC: LexSpec  = LexSpec { keywords: JASS, puncts: &[/* ... */], /* ... */ };
const VJASS_SPEC: LexSpec = LexSpec { keywords: VJASS, block_comment: Some(("/*", "*/")), ..JASS_SPEC };
```

**A dialect is chosen per file**, so a project can mix them: plain JASS,
vJASS with embedded Zinc, and later other dialects such as the Chinese
JASS variant, whose options will build on the same mechanism. A file
declares its dialect in a header comment, read by
`directive::header_directive`:

```jass
// @dialect vjass
```

- **Default.** No declaration means the **base language** (plain JASS).
  A file opts *into* extensions, never out of them, and an unknown name
  also falls back to the base. In the editor, a file that belongs to a
  project (a `wc3.bni` in its folder or above) falls back to the
  project's default dialect first; see the
  [`wc3-rs` README](../wc3-rs/docs/projects.md). The library API itself
  never looks at the file system.
- **A default may only grow by what can't mean anything else.** A
  base language can have two modes: strict, exactly what the game
  reads (for checking compiled code), and the default that grows it
  (JASS's: jass-vm). No strict program may break, or read another way,
  in the default: an
  addition only gives a meaning to what strict rejects (JASS's `!`,
  `&&`, `||`, `+=`, `-=`), never takes a name from it (a keyword
  `scope` would break `integer scope = 1`: that's a dialect's, opted
  into). See the [`jass-rs` README](../jass-rs/README.md#strict-jass-and-jass-vm).
- **Header only.** Only the header is read: the leading blank and comment
  lines.
- **Safe for other tools.** The setting is an ordinary comment, so
  JassHelper, the game and other tools ignore it.

**A format whose words are data has no keywords.** In FDF, `Frame`,
`Width`, `INHERITS` and `TOPLEFT` are names the game gives a meaning to,
not grammar: its `LexSpec` activates no keyword, and one rule parses
every statement (name, values, an optional block), whatever its name.
Never hardcode the names such a format happens to use today; the
program that reads the document decides what a name means. Its names
(FDF's frames and keys, declared by a statement's shape) are symbols
in `Scope::Data`: matched by name across the files, apart from code's.
Code refers to them softly: `strings::literals` gives every quoted
string of a text (its value, its text's span inside the quotes), and a
consumer links the ones whose text is such a name, whatever they're
passed to.

So an optional dialect (vJASS on top of JASS) is **not a second parser**.
It's a bigger keyword set, maybe extra puncts and comment forms, plus
grammar flags for the constructs it adds. Shared spellings share a
variant: JASS `and` and Lua `and` are both `Kw::And`, and Zinc and Lua
`while` are both `Kw::While`. The meaning is up to each parser.

### 3. Keyword activation happens in the lexer, not the parser

A word whose keyword is inactive in the current `LexSpec` lexes as a
plain `Ident`. This matters because a dialect's keywords are valid names
in the base language: `local integer library = 1` is fine in plain JASS.
If the lexer always produced `Keyword(Library)`, every parser rule
expecting a name would have to turn it back into one. With activation in
the lexer, a parser never sees a keyword its dialect doesn't have.
Grammar flags then only decide which *constructs* are allowed.

### 4. Embedded languages: one token, then hand over control

A host language can contain blocks of another language between directive
lines. vJASS has `//! zinc` ... `//! endzinc`, for example. This is
declared, not hand-coded:

```rust
const VJASS_SPEC: LexSpec = LexSpec {
    embeds: &[EmbedSpec { lang: "zinc", open: "//! zinc", close: "//! endzinc" }],
    /* ... */
};
```

1. **Lexer.** A directive must stand alone on its line (indentation
   allowed) and is matched ignoring whitespace, so `//!zinc` counts. The
   lexer swallows the whole block into **one**
   `TokenKind::Embedded(Embedded { lang, source, first_line, open, close })`
   token. The host lexer never tokenizes the embedded code. Without an
   `EmbedSpec`, the same line is just a comment.
2. **Host parser.** Where the block is allowed (vJASS: top level), it
   passes control: `zinc_rs::parse_at(&block.source, block.first_line)`.
   It wraps the result in an AST node (`TopLevel::Zinc`) and continues
   with the next host token. Elsewhere the token is a normal "unexpected
   token" error (`embedded zinc block`).
3. **Positions stay file-absolute.** The embedded crate lexes with
   `tokenize_at` / `tokenize_lossy_at(src, spec, first_line)`. Blocks
   start on a line boundary, so only the line needs offsetting. Its
   errors, AST spans, diagnostics and semantic tokens need no
   translation.
4. **Every feature delegates the same way.** Lint, tree, query and
   semantic highlighting all hand the block to the embedded crate. Its
   directive lines are highlighted as `macro`. An unterminated block is a
   lex error at its opening directive, and the tolerant lexer still
   returns the block to EOF.
5. **The embedded crate exposes `_at` entry points**, such as `parse_at`
   and `semantic_tokens_at`. Dependencies point from host to embedded
   (`jass-rs → zinc-rs`), never back.

### 5. Positions: one internal convention, convert at the boundary

`Span` is 1-based line and 1-based **codepoint** column, end-exclusive.
Statements and declarations may carry `Span::whole_line(line)`, while
expressions carry exact spans. Consumers convert at the edge:
`ColumnEncoding::Utf16` for VS Code/LSP, `Utf8` for byte offsets. Never
store a second encoding on AST nodes.

Lines end at `\r\n`, `\n` or a lone `\r`, each one break, in every
language and everywhere (a `//` comment too): as VS Code counts lines,
so a span is where the editor shows it. `Cursor` counts them so, and
anything that finds a line by its number (a linter reading a literal's
text, the editor's server, a build) goes through `lines` (`line_starts`,
`lines`, `split`, `split_inclusive`), never `str::lines` or
`split('\n')`. pjass ends a JASS comment only at `\n` (two of its tests
say so); that's taken for a mistake of pjass's author, not the game's
reading: nothing shows the game does it. What the game does with a lone
`\r` (in a comment, in code) needs tests run in the game itself before
anything is read otherwise.

### 6. Two pipelines: strict for analysis, tolerant for the editor

- **Strict:** `tokenize` (first error wins) → parser → AST → lint, tree
  rendering, queries. A file that doesn't parse gets one `ParseError` and
  no lint.
- **Tolerant:** `tokenize_lossy` (skips bad characters and unterminated
  literals, collects comments) → token-level classification → semantic
  tokens. Editor features like highlighting **must not depend on a
  successful parse**, because the code being typed is usually broken.
- **One lexer for everything that colors source.** The HTML viewer's
  source panel runs the language's own `LexSpec` through
  `tokenize_lossy` too, never a separate hand-written highlighter. So the
  viewer, the editor and the parser always agree on what a keyword,
  string or comment is. Embedded blocks are colored by their own
  language's spec (`HtmlLang::embedded`).
- **Multi-line tokens.** Lua long strings and AngelScript heredocs keep a
  real `end_line` (`Token::spanning`). Every consumer splits them per line
  where it needs to: `semantic::encode` and the HTML viewer do.
- **Line-oriented data formats** (BNI) are the one exception to the
  shared lexer: when a character's meaning depends on its place in the
  line and values are free text, the crate has its own line scanner
  with its own token kinds. That scanner is then *the* lexer: the
  parser, the semantic highlighter and the viewer all read it, and the
  viewer gets its colors as semantic tokens via `render_html_tokens`.
  Such a format also parses line by line and never fails as a whole: a
  malformed line becomes an error in the document and parsing goes on.
- **Never stall.** A tolerant parser or classifier must always make
  progress. When a construct is cut off (an unclosed parameter list, for
  example), it ends it at the first token that can't belong to it,
  instead of swallowing the rest of the file.

### 7. Errors and messages

- A `ParseError` carries `line`, `col` and `end_col` of the offending
  token, so the editor can underline it exactly.
- Messages use `Display`, never `Debug`: `expected ')', found '{'`,
  `unexpected token in expression: 'endfunction'`. Never print Rust
  variant names.
- **Recognize misplaced code, then report it.** A construct that is
  well-formed but in the wrong place, such as a JASS `if` at the top
  level, is parsed in full and kept in the AST. Lint then reports it
  with the fix ("move it into a function"). The parse doesn't fail, so
  the rest of the file still gets its tree, lint and highlighting, and
  the message can say what to do instead of "unexpected token".
- Lint returns shared `Diagnostic`s (`Level::Error` / `Warning`, a whole
  line), sorted by line. A rule that knows exactly what it's about marks
  that (`Diagnostic::at(span)`): an empty `else` is marked on `else`, not
  on its `if`. A rule may offer a **fix** (`with_fix`, `Fix`: a title and
  edits on spans), which the editor shows as a quick fix; the AST keeps
  whatever spans the fix needs. Each names its **rule** (`diagnostic::rule`), one
  id per check across languages; `RULES` lists them with whether each is
  on by default. A new check gets an id there, and a row in the rule
  tables of wc3-rs's `docs/lint.md`.
- **Groups** (`diagnostic::group`, `GROUPS`) switch several rules at once;
  a rule lists the groups it belongs to (`Rule::groups`). A group id is
  never also a rule id. `strict` holds the checks for **strict JASS, as
  the game reads it**: what this toolchain accepts beyond the game's
  grammar (such as left-out `takes` / `returns`) is fine by default in
  jass-vm, reported once a project turns `strict` on, and always an
  error in the strict dialect (compiled code: a built `war3map.j`). A
  relaxation of the game's grammar gets a rule in `strict`, so what a
  build makes can be checked as the game reads it.

### 8. Parsing technique

- Hand-written recursive descent over a `TokenStream`
  (`peek`/`check`/`eat`/`expect`/`nth_kind`/`prev`).
- Binary operators are one `TokenParser::left_assoc` call per precedence
  level. Precedence is language-specific and documented in the language
  README. For example, JASS and Zinc bind `and`/`&&` *looser* than
  `or`/`||`.
- Literals use the shared scanners (`literal`): decimal and hex ints,
  reals, `"strings"` with escapes, `'rawcodes'`. A language whose
  strings are paths (FDF) sets `raw_strings`: no escapes, a backslash
  is itself. JASS sets `jass_literals`, its strings and rawcodes as the
  game reads them (Game.dll 1.26's lexer, checked by wc3-run's
  `tests/maps/literals`): a quote takes everything up to the closing one, line
  breaks included; a string's escapes are the game's (`\b \t \r \n \f \" \' \\`,
  any other an error); a rawcode is its bytes (`literal::rawcode_bytes`, a lost
  byte, U+FFFD, one), or one of those escapes alone (`'\n'` is 10); a
  backslash anywhere else in one is an error, as the game refuses it.
  JASS's integers set `wrapping_ints`: any length, wrapping (the game
  reads every one into 32 bits, wrapping). A byte-order mark is whitespace in every language.

### 9. Editor integration (VS Code)

- Semantic highlighting uses only VS Code's **standard** token types and
  modifiers (`semantic::SemanticType` / `SemanticModifier`, all 23 + 10, in
  documented order). The legend is served from Rust (`semantic::legend`),
  so indices are defined in one place.
- Identifier classification is token-based (see principle 6). It should
  read declarations by their fixed token shapes and gather file-wide names
  (constants, types, natives) in a first pass.
- The server dispatches on the document's `languageId`. Everything past
  that dispatch uses the shared types and is language-agnostic.

### 10. Tests and layout

- Unit tests sit next to the code as `foo.test.rs`, included from
  `foo.rs` via `#[cfg(test)] #[path = "foo.test.rs"] mod tests;`.
- `tests/`: integration tests (`integration.rs`), CLI tests
  (`cli_launch.rs`), and golden HTML snapshots of every fixture
  (`html_snapshot.rs`). Regenerate those with
  `UPDATE_SNAPSHOTS=1 cargo test --test html_snapshot` and review the diff.
- A refactor of shared code must leave every language's snapshots
  byte-identical, unless the change is intended.
- `cargo test` and `cargo clippy --all-targets` stay clean in every crate.

### 11. Documentation

READMEs are written for the one who works on the code (mostly Claude),
not as a crate's shop window. Every WarRaft repository's README has the
same order, and leaves out what the code or a well-known manual already
says (installation, badges, licence sections, marketing, long examples
repeating doc comments, a public language's general syntax):

1. A paragraph: what it is, who uses it.
2. **At a glance:** where the code is (file → what's in it), build and
   test commands (corpus variables), CLI, related repositories.
3. **Rules:** what the code must keep to, and decisions with their
   reasons (dated when they're the user's).
4. **Status:** what isn't done yet, the plan.
5. **Reference:** formats, syntax beyond the well-known (our extensions,
   the game's way), lint rules, tables — what can't be read off the code
   quickly.

- `parser-rs/README.md` (this file) holds the shared design and modules;
  a language crate's README its language's particulars, parser status and
  lint rules.
- **No reports in a README** (the user, 2026-12-26). What was done and
  measured goes where it's needed (a rule, a gotcha, a table's number, "tried
  and dropped" with its reason, the source file's own `//!`) or nowhere: git
  has the rest. A plan's line goes once it's done.
- A README grown past a few hundred lines keeps the map, the rules, the plan
  and an index; its reference goes to `docs/*.md` by topic (wc3-run's is the
  example).
- Code comments and docs are in English.

### 12. Binary formats

The game's binary files (object data, `war3map.w3i`, `.doo`, ...) get a
crate each, like a language, built on the `bin` module:

- **Read field by field** with `bin::Reader`, the way the format is laid
  out. No derive macros or generic schema: the layouts branch on version
  and file type (`.w3d` has levels only since version 2), and plain code
  says so most clearly.
- **Errors carry the byte offset** (`BinError`) and say what was wrong in
  words: `field uhpm has unknown value type 7 (at byte 0x18)`. A count
  is checked against the bytes left (`Reader::count`), so a corrupt file
  fails instead of allocating gigabytes. Strings are UTF-8, and what
  isn't (an old map's own code page: Windows-1251's `в` is `0xE2`) is
  kept, never guessed: each such byte a raw character (`bin::RAW` + the
  byte, the last plane's private use; `bin::decode` / `encode`), written
  back as that byte, shown in text forms as `\x{E2}` (bni-rs
  `string`).
- **Reading and writing are exact.** Each crate writes with
  `bin::Writer`, and `write(parse(bytes)) == bytes` for every real file.
  Whatever the format stores, the data model keeps, even values the game
  ignores, so the editor can show a file as text and save it back
  without changing a byte it didn't mean to. Bytes after the end of the
  data are an error.
- **`Rawcode`** is the shared four-character id. It displays as its
  characters (`hfoo`) or, when one isn't printable, as `0x` and the
  big-endian value, the way JASS writes `'hfoo'`; `Rawcode::parse`
  reads both back.
- **Tested on real files.** Unit tests build files byte by byte; a
  `corpus` test (ignored by default) checks the round trip over a folder
  of files taken from real maps.

### 13. Formatting only moves lines

A formatter (`format`) never adds, removes, joins or splits a line: it
moves each one left or right to its level, and within a line it only
adds spaces a language asks for (JASS: around a binary operator and
after a comma, where they touch), never taking one away. So every line
number (a diagnostic's, a map's script error, a breakpoint) still means
the same line, and a line's text changes by whitespace alone.

- **A language gives levels, the shared code the edits.** A language
  says where each line goes (`Indent`: `Level(n)`, `Keep`, `Follow(line)`);
  `format::edits` turns that into edits of the lines it changes, each
  level the editor's unit (spaces or a tab), for a whole file or a range
  of lines. A line of whitespace alone is emptied.
- **Tokens, not the AST**, read tolerantly (`tokenize_lossy`): code
  that doesn't parse, as it's typed, formats too.
- **What isn't code's layout doesn't move by itself.** A line a string
  goes on into stays (`Keep`: its whitespace is the string's); a line a
  block comment goes on into moves with the comment's first line
  (`Follow`), keeping its own alignment (`literal_lines`).
- **`{ }` languages share one engine** (`format::braces`, Zinc and
  AngelScript, on `blocks::brackets`): a line inside a bracket is a level deeper than the line
  the bracket opened on (brackets opened on one line count once), a line
  starting with closing brackets stands where the first of them opened
  (`});` under `function() {`), and a statement going on to the next line
  (the line before doesn't end in `;`, `{`, `}`, `,` or `:`) is one
  deeper. `BraceStyle` holds what brackets can't say (`case` labels).
  A keyword language (JASS) finds its blocks by its tokens into
  `blocks::Block`s (`jass_rs::blocks`), and its levels are
  `blocks::levels` of them.
- **One block model for every use** (`blocks`): a language's blocks
  (opener, closer, line, parts like `else`, end, where an unclosed one
  stops) give the formatter's levels, the editor's folds
  (`blocks::folds`), declarations' ends (outline, sticky scroll) and
  what a line break closes (`blocks::to_close`, `blocks::Close`,
  `blocks::lacking` for a missing `then` / `do`). They're built by one
  `blocks::Builder` (open, part, close, finish): a language only says
  which of its tokens open, split and close what (`jass_rs::blocks`,
  `lua_rs::blocks`, their own exceptions: `function interface`, a
  `while`'s `do`);
  `{ }` ones by `blocks::brackets` (Zinc, AngelScript, cJass), a
  declaration's body the `{` its statement has after the name
  (`blocks::body`). Read tolerantly, as code is typed: a closer closes
  the innermost open block it closes (a kind is its closer: Lua's `end`
  closes any), those inside left open stop there (`stop`: the closer's
  exact place). Nothing else finds blocks: `format::braces` lays lines
  out by `blocks::brackets` too (`{ }`, `( )`, `[ ]`; the editor's
  blocks are the `{ }` ones).
- **Embedded blocks format as their language**, at their directives'
  level (`indents_at(src, first_line, base)`).

---

### 14. Headers, includes and macros (planned)

Designed in the [`wc3-rs` README](../wc3-rs/docs/languages.md); what
belongs here:

- **Header settings** (`settings`, built). A file's `@section.key=value` lines at its top,
  before code, in its language's comment, read before it's parsed and
  fixed while it is. They're
  tokens: a setting in a header, a plain comment below it. Lint
  suppressions (`@lint-ignore`) are tokens wherever they stand: they
  filter diagnostics, they don't change the reading.
- **One expansion engine** for macros (cJass's `define`, vJASS's
  `textmacro`) and includes (`//! import`, `include`: text put in place,
  anywhere in the code). Every token it gives carries where its text is
  written and the chain of expansions that made it (clang's spelling
  and expansion locations): a diagnostic goes to the `define` when only
  the macro's body causes it (once), to the use when an argument does,
  the other place as related information. The build uses the same
  engine, so the lint reads what the build writes.
- **Units**: a file nothing includes is read with its includes in
  place; includes form a graph (a cycle an error); a file included twice
  is read in both places.

## Modules

| module       | what                                                                                    |
|--------------|-----------------------------------------------------------------------------------------|
| `span`       | `Span` (1-based line, codepoint columns) + `ColumnEncoding` (UTF-16/UTF-8)              |
| `lines`      | line breaks, one rule: `\r\n`, `\n`, a lone `\r`; `line_starts`, `lines`, `split`, `split_inclusive`, `line`, `line_count`, `normalize` |
| `cursor`     | `Cursor`: char-by-char lexer cursor with line/col, trivia/comment skipping              |
| `markup`     | the game's markup in a text it shows: `|cAARRGGBB`, `|r`, `|n`, formats (`%d`), links, `TRIGSTR_<n>`; `scan`, `marked_tokens` (a string's highlighting), `slashes_in_links` |
| `literal`    | scanners: numbers per `NumberSpec`, quoted strings, rawcodes, Lua long brackets, heredocs |
| `kind`       | `TokenKind`, `Kw` + `KwSet`, `Punct`, `Embedded` (an embedded-language block)           |
| `lexer`      | `LexSpec` (`LexSpec::BASE` + options), `EmbedSpec`; `tokenize`/`tokenize_lossy` (+ `_at`) |
| `token`      | `Token<K>`, `ParseError`, `TokenStream<K>`, `TokenParser::left_assoc`                   |
| `semantic`   | VS Code's 23 standard token types + 10 modifiers, legend, lexical layer, wire `encode`  |
| `settings`   | a file's settings: `header` (its `@section.key=value` lines, where each part is), `Settings` (the language sections, cJass's features, `[lint]`; defaults, `set` checking a key wherever it's written, `Scope` file or project, `apply` a header, `conflicts`) |
| `strings`    | `literals`: every quoted string of a text, its value and its span inside the quotes (soft links by text: a frame's name in code) |
| `expand`     | text put in place with where each piece is written: the one engine of macros and includes (principle 14; started) |
| `symbols`    | `Occurrence` (a declared or referenced name, its `SymbolKind`, `Scope` and namespace), and namespace lookup (`lookup_chain`, `resolve`): the input of the editor's symbol index |
| `diagnostic` | lint `Diagnostic` + `Level`; rule ids (`rule`) and the rule list (`RULES`, `find_rule`); groups (`group`, `GROUPS`, `find_group`); `Edit` / `Fix`, and `apply_edits` to apply edits to a text |
| `quickfix`   | the light bulb's fixes of Zinc, Lua, AngelScript (JASS: `jass-rs` `fix`): `actions(src, Language, Found, from, to)`, an empty `else`, an unused local whose value is a literal or a name (AngelScript: of a value type), a modifier that does nothing; found by tokens, proved by the tree read again (`meaning`: lines and empty `Else`s aside) |
| `format`     | formatting that only re-indents lines: `Indent` per line, `edits` (a file or a range of lines), `braces` (`{ }` languages, `BraceStyle`), `literal_lines` |
| `tree`       | labelled `Node` tree, `render_tree` (box drawing), `render_dot` (Graphviz)              |
| `bin`        | binary files: little-endian `Reader` / `Writer`, `BinError` (message + byte offset), `Rawcode` |
| `html`       | `render_html`: the offline AST viewer, source colored by the language's own lexer; `render_html_tokens` colors it from semantic tokens instead (BNI) |

## Adding a language or dialect

1. **Keywords.** Add any missing words to `Kw` in `kind.rs`, one line
   each and grouped by language, then build the language's `KwSet`. For a
   dialect, `union` its extras onto the base set.
2. **Operators.** Add missing operators to `Punct` and list the
   language's operators in its `LexSpec`. Matching is longest-first.
3. **Lexical forms.** If the generic lexer lacks one, add it as a
   `LexSpec` option rather than writing a separate lexer. The options so
   far:

   | option                 | effect                                   | used by       |
   |------------------------|------------------------------------------|---------------|
   | `line_comment`         | line comment opener (`//`, `--`)         | all           |
   | `block_comment`        | `/* */`-style block comments             | vJASS, Zinc, AS |
   | `rawcodes`             | `'abcd'` packs into an integer, `'a'` is its byte | JASS, Zinc |
   | `single_quote_strings` | `'...'` is a string                      | Lua, AS       |
   | `long_brackets`        | `[[...]]` strings, `--[[ ]]` comments    | Lua           |
   | `heredocs`             | `"""..."""` strings                | AS            |
   | `hash_directives`      | `#` to the end of its line: a directive, kept as a comment (`#include`) | AS |
   | `numbers`              | exponents, `.5`, `0b`/`0o`/`0d`, `1.5f`  | per language  |
   | `embeds`               | embedded-language blocks                 | vJASS         |
4. **The crate.** Give it the same layout as the existing crates: `token`,
   `lexer`, `ast`, `parser`, `lint`, `printer`, `query`, `html`,
   `semantic`, `main`, plus a README with the syntax reference and parser
   status.
5. **Editor.** Add the language to the server's `languageId` dispatch and
   to the extension's `LANGUAGES` / `package.json`.

This is how `lua-rs` describes Lua (abridged):

```rust
use parser_rs::{Kw, KwSet, LexSpec, NumberSpec, Punct};

pub const SPEC: LexSpec = LexSpec {
    keywords: KwSet::of(&[Kw::Function, Kw::End, Kw::Local, Kw::Nil /* ... */]),
    line_comment: "--",
    single_quote_strings: true,
    long_brackets: true,
    numbers: NumberSpec { exponent: true, leading_dot: true, ..LexSpec::BASE.numbers },
    puncts: &[Punct::Plus, Punct::DotDot, Punct::TildeEq, Punct::Hash /* ... */],
    ..LexSpec::BASE
};
let tokens = parser_rs::tokenize(src, &SPEC)?;
```
