# houndUI format, v0.2 (draft)

A response is Markdown with a small set of components written like JSX. Models
already write both, so the format needs little teaching, and a half-written
response is always a valid prefix of a finished one.

The catalog is the only definition of the components. The system prompt, the
validator and the renderers all read it, so they always agree.

## Catalog: packs and custom components

A catalog is built from packs (`spec/packs/<name>.json`) and an app's own
components, in that order:

- `core` is always included: layout, text blocks, numbers, charts, forms and
  buttons. Other packs are opt-in per app, so a component costs prompt tokens
  only where it's used (about 22 tokens a component).
- An app's own components use the same JSON as a pack, or come from a JSON
  Schema of their props (Zod 4: `z.toJSONSchema`). Strings, numbers,
  booleans, string enums, URLs and arrays of strings map to attributes; other
  shapes are rejected, since a model can't write them in an attribute.
- A name defined twice is an error, never an override, so an app can't
  replace a built-in component by accident. Definitions are checked when the
  catalog is built: names, content kinds, attribute types, enum defaults,
  parents, alias targets, and that `tone` uses the shared values.
- Each renderer draws the components it knows. An app registers renderers
  for its own; a component with none shows its attributes as a list and then
  its content, so nothing the model wrote is lost.

## Document

- The document is the root. There is no `root` statement to forget and no
  names to wire up: a component's place in the tree is where it's written.
- Text between components is Markdown.
- Anything the model writes before or after the UI (a sentence of intro, for
  example) is just Markdown and renders as text.

### Markdown subset

CommonMark plus GFM tables, limited to: ATX headings (`#` to `######`),
paragraphs, emphasis and strong, inline code, links, images, unordered and
ordered lists, block quotes, fenced code, thematic breaks and tables.

Raw HTML is never rendered as HTML, but models write some anyway (`<strong>`
and `<br>` in about one answer in ten), so it is read as formatting:

- `<br>` is a line break, `<p>` and `<div>` are paragraph breaks (line breaks
  inside a table cell), `<h1>` to `<h6>` are headings.
- `<strong>`/`<b>`, `<em>`/`<i>`, `<u>`, `<s>`/`<del>`, `<code>`, `<small>`,
  `<sub>`, `<sup>`, `<mark>` and `<kbd>` keep their meaning. Their attributes
  are dropped and unclosed ones are closed where the text ends.
- `<span>`, `<font>`, `<a>` and other layout tags are dropped; their text stays.
- Anything else, and anything inside code, is text.

## Components

```
<Name attr="value" other=42 flag>content</Name>
<Name attr="value" />
```

- A component name starts with an uppercase letter. `<div>` or `<br>` is text.
- Attribute values are quoted strings. Numbers and `true`/`false` may be
  unquoted; JSX-style `{value}` is accepted and unwrapped. A bare attribute
  (`required`) means `true`.
- List attributes separate values with ` | `: `options="S | M | L"`.
- Components whose content is `none` are void, like HTML's `<br>`: they never
  need closing, and a stray `</Input>` is ignored.
- Only the attributes listed in the catalog exist. `!` in the prompt marks a
  required attribute; an enum lists every allowed value, the first being the
  default.
- An attribute name means the same thing on every component, with the same
  values: `tone` is always `neutral`, `info`, `success`, `warning` or `danger`.
  (In v0.1 Stat's tones lacked `info` and Callout's lacked `neutral`; models
  wrote the missing one in 8 of 10 answers.)

### Aliases

Some names models write on their own for something that exists: `<Table>` (a
section holding a table), `<Column>` (one cell of Columns) and `<Buttons>` (a
row of buttons). The catalog lists them under `aliases`; they are read as the
component they mean and reported as a note, never taught in the prompt.

### Content kinds

| Kind | Between the tags |
|---|---|
| `any` | Markdown and components |
| `text` | inline text (a label) |
| `table` | a Markdown table: first column labels, other columns series; the separator row may be left out |
| `images` | Markdown images |
| `list` | a Markdown list |
| `only:<Tag>` | only those components (`Tabs` holds `Tab`s) |
| `none` | nothing (void) |

A component with a `parent` (like `Tab`) is only valid inside that parent.

### Inline components

Any component may sit inside a Markdown table cell (models put badges,
avatars and buttons in cells), and `Badge` and `Button` may also appear inside
a sentence. They render in place without breaking the table.

### Emojis

Renderers strip emojis from everything a model writes (©, ® and ™ stay), and
the prompt asks for none.

## Device pack

`spec/packs/device.json` reaches the device's own hardware and apps. Each
component is native on every platform, and a web page without JavaScript gets
a fallback that still works:

| Component | iOS (SwiftUI) | Android (Compose) | Web with the DOM renderer | Web without JavaScript |
|---|---|---|---|---|
| `Map` | MapKit, markers, route; addresses geocoded on device | Maps Compose or osmdroid | MapLibre with OpenStreetMap tiles | numbered pins on a plain schematic, no tiles; every place links to OpenStreetMap |
| `Camera` | camera capture, or the photo library | CameraX / `TakePicture` | `capture` file input | `<input type="file" accept="image/*" capture>` |
| `Scan` | VisionKit `DataScannerViewController` | ML Kit barcode scanning | `BarcodeDetector`, else typing | type the code or photograph it |
| `Location` | `LocationButton` (one-time permission) | fused location provider | Geolocation API | a city or address field |
| `File` | `fileImporter` | `OpenDocument` | file input | file input, `accept` from the list |

Rules that hold on every platform:

- The model only asks. Nothing is captured, read or sent until the user acts:
  a tap opens the camera or shares the location, and values leave the device
  only when the user submits the form they belong to.
- The operating system's own permission prompts apply; a renderer never works
  around a refused permission, it falls back to the typed field.
- `Location` defaults to approximate. Precise location needs `precision="precise"`
  and the platform's precise-location permission.
- Device components are form fields: their values are submitted with the
  form, photos and files as multipart uploads, a location as coordinates.

## Streaming

The format is designed so the core only ever reads the new text and never
re-reads what it has already processed.

**A value is committed only once it is complete.** This one rule replaces the
per-component patches OpenUI needed (`step` arriving last, cut-short URLs,
truncated `$state` defaults, `max` arriving as "800" before "8000"):

- A component appears when its opening tag is complete (`>` received), with
  every attribute final.
- Text streams word by word.
- A table row counts at its newline. A chart draws when its closing tag
  arrives and shows a placeholder of the same size until then.
- Numbers, enum values and URLs are only ever read in full.

**Finished nodes never change.** A closed component is final, so renderers
never redraw it. Nodes are identified by their position in the document, never
by an array index that can shift.

**One parser.** Parsing a whole response is streaming it in one chunk; the
test suite checks that every split of every recording gives the same tree.

## Validation and repair

Lenient where the intent is clear, strict where it isn't:

- Enum values match without case, and a few common synonyms are accepted
  (`error` means `danger`, `column` means `bar`). These are reported as notes.
- An invalid value is resolved at its edge (OpenUI's #729 rule): use the
  default if there is one; otherwise drop an optional attribute, or invalidate
  the component if the attribute is required. A bad table row drops only that
  row.
- An unknown component is dropped and its content kept as text.
- Every problem is reported as a diagnostic tied to its line, so a repair pass
  can rewrite just that line. Truncation is reported, never silent.

## Output (draft)

The core turns a stream of chunks into a stream of operations:

| Op | Meaning |
|---|---|
| `open id type attrs` | a component or Markdown block starts |
| `text id chars` | text appended to an open node |
| `close id` | the node is final |
| `diag line class detail` | a diagnostic |

Renderers apply operations to their platform's views. The HTML renderer in the
core turns them into HTML as they arrive, so a server can stream a page with no
JavaScript on the client.

## Versioning

Every pack carries a version, and a built catalog has a hash of everything in
it. The prompt's hash is recorded with every benchmark run, so results are
tied to the exact prompt the model saw.
