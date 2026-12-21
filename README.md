<div align="center">

# Rust.XML

**First-party XML library for Notepad++.**

Well-formedness parsing, DOM manipulation, serialization, and an XPath
query subset — built as the project's own pugixml replacement.

[![CI](https://github.com/notepad-plus-plus-plus-plus/Rust.XML/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/notepad-plus-plus-plus-plus/Rust.XML/actions/workflows/ci.yml)

</div>

Rust.XML is one of the Notepad++++ project's independent Rust libraries.
Notepad++ reads and writes XML for configuration, session, plugin
descriptors, and document filters through pugixml; this crate is the
project's own implementation of that functionality, useful independently of
the editor application as well.

The crate is dependency-free, `forbid`s `unsafe` code, and works on any
platform supported by the Rust standard library.

## Status

Early development. The parser, DOM, serializer, and the XPath subset are
implemented and tested.

| Component | Status |
| --- | --- |
| Well-formedness parser (elements, attributes, entities, char refs, CDATA, comments, PIs, XML declaration, DOCTYPE capture) | Implemented, tested |
| Error reporting with byte offset, line, and column | Implemented, tested |
| Attribute-value normalization (literal whitespace → space, character references untouched) | Implemented, tested |
| Line-ending normalization (`CRLF`/`CR` → `LF`) per XML 1.0 | Implemented, tested |
| Byte input: UTF-8 / UTF-16 LE+BE / UTF-32 LE+BE, with and without BOM | Implemented, tested |
| DOM: arena-based tree, navigation, mutation (create/append/remove, attributes) | Implemented, tested |
| Path-based lookup (`find_all("a/b/c")`, wildcards) | Implemented, tested |
| Serialization: compact and pretty with correct escaping | Implemented, tested |
| XPath subset (paths, `*`, `//`, `@attr`, `text()`, `[N]`, `[last()]`, `[@a='v']`, `contains`, `starts-with`, `not`) | Implemented, tested |
| DTD validation, internal-subset expansion, custom entities | Not supported (undefined entities are errors) |
| Namespace prefix resolution (`xmlns` semantics) | Not yet implemented; names kept as written |
| Other legacy encodings (via Rust.CED) | Planned integration |
| Full XPath 1.0 | Out of scope for the first milestone |

## Design notes

- **Honest failure.** Anything outside the supported grammar — undefined
  entities, DTD constructs, unsupported XPath — is an explicit error with a
  source position, never a silent wrong answer.
- **Text is preserved.** Whitespace in text content is kept exactly; pretty
  printing only reflows pure element structure and leaves mixed content
  inline.
- **Entity handling.** The five predefined entities and character
  references are decoded; without DTD support, other entities are undefined
  by definition and rejected.
- **UTF-16 without a BOM** is auto-detected using the XML specification's
  `<?` byte-pattern rule.

## Example

```rust
use rust_xml::{parse, xpath};

let doc = parse(r#"<config version="2"><files><file lang="rust">main.rs</file></files></config>"#).unwrap();
assert_eq!(
    xpath(&doc, "/config/files/file[@lang='rust']/text()").unwrap().as_str(),
    Some("main.rs"),
);
```

## Building and testing

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build --release
cargo bench   # optional timings; prints measurements, asserts nothing
```

## Repository layout

- `crates/rust-xml/src/parser.rs` — well-formedness parser
- `crates/rust-xml/src/dom.rs` — arena DOM, navigation, mutation
- `crates/rust-xml/src/ser.rs` — compact and pretty writers
- `crates/rust-xml/src/xpath.rs` — XPath subset engine
- `crates/rust-xml/src/bytes.rs` — BOM/UTF-16/UTF-32 byte input layer
- `crates/rust-xml/src/names.rs` — XML 1.0 name productions
- `crates/rust-xml/tests/xml_api.rs` — integration tests
- `crates/rust-xml/benches/timings.rs` — timing harness

## Development status and licence

Development branch: `develop`. The project's licensing decision is pending at
the organization level; no licence is claimed or distributed yet.
