# Quality audit (Q1)

How our answers look next to OpenUI's, what was wrong, what Q3 fixed and
what is still open. The numbers come from `bench/quality/run.mjs` (web) and
`bench/compose/src/main/kotlin/Check.kt` (Compose); the scoreboard reads
`results.json` and `compose-results.json` from this folder.

## What was checked

- 176 answer pairs, ours and OpenUI's chat library for the same brief and model
  (Nemotron 3 Ultra): 44 of the 46 regular briefs once each (the provider
  failed on the other two for OpenUI), 10 regular briefs twice from the v0.3
  run, and the 7 packs' 8 briefs twice each.
- Web: both renderers in Chrome at 390 px (a phone) and 760 px (a chat column),
  nothing loaded from outside the page. `check.js` looks for: the page
  scrolling sideways, things past the answer's edge, clipped text, IDs and
  words broken inside, text under 11 px (chart text included), runs of under
  16 characters a line, one word alone on a heading's last line, text within
  8 px of a card's edge, a lone card on a last row, and cards of uneven height
  side by side. axe's color-contrast rule runs too and is counted on its own.
- Compose: the same answers in desktop Compose at 390 and 760 dp, read from the
  semantics tree and each text's layout. Chart labels are drawn on a canvas,
  so they aren't checked there.
- SwiftUI: screenshots from `bench/native` looked at by hand. There is no
  automatic check yet; SwiftUI doesn't expose its text layout.
- ChatGPT: not yet. It needs screenshots taken by using ChatGPT normally (see
  the end of this file).

"Before" is the last commit before this work (f04a600) and "after" is this
change, both checked by the same final checker.

## Web

| | before | after | OpenUI |
|---|---|---|---|
| Defects per answer, 390 px | 2.73 | 0.11 | 0.68 |
| Defects per answer, 760 px | 1.35 | 0.03 | 0.3 |
| Clean answers, 390 px | 93 of 176 | 161 of 176 | 124 of 176 |
| Clean answers, 760 px | 127 of 176 | 171 of 176 | 146 of 176 |
| Answers with low-contrast text | 0 | 0 | 176 of 176 |

OpenUI fails axe's contrast rule on every answer (2,887 elements at 390 px). That is counted on its own and left out of the defects above.

## Compose

| | before | after |
|---|---|---|
| Defects per answer, 390 dp | 2.82 | 0.12 |
| Defects per answer, 760 dp | 1.50 | 0.08 |
| Clean answers, 390 dp | 100 of 176 | 164 of 176 |
| Clean answers, 760 dp | 141 of 176 | 166 of 176 |

OpenUI has no Compose renderer to compare with.

## What was wrong, by how often it happened

Web, ours, both widths together (390 px + 760 px), before and after, with OpenUI's for scale:

| Defect | before | after | OpenUI |
|---|---|---|---|
| IDs, dates and codes split | 372 | 9 | 36 |
| text under 11 px (mostly chart labels) | 176 | 0 | 0 |
| runs of under 16 characters a line | 108 | 3 | 12 |
| one word alone on a heading's last line | 29 | 7 | 0 |
| words split without a hyphen | 16 | 3 | 2 |
| something past the answer's edge | 7 | 0 | 26 |
| the page scrolling sideways | 7 | 0 | 18 |
| text within 8 px of a card's edge | 3 | 2 | 7 |
| text cut off | 0 | 0 | 71 |

On Compose the biggest were the same kinds plus some of its own: avatar
names drawn inside the 40 dp circle when no image loader was set (each
letter on its own line), rows of two texts where the first took all the
width (the select's arrow, a follow-up's arrow, a citation's source line),
fixed-width time columns too narrow for "09:00–09:30", calendar days too
narrow for their labels, titles stranding their last word (desktop Compose
ignores `LineBreak.Heading`, so titles are balanced by measuring), and cells
in a Columns row capped at an intrinsic height that came in short.

## What changed (Q3)

In the core, so every platform gets it:

- Columns are planned from their content: the most cells a row holds and the
  narrowest a cell may get (`rust/core/src/layout.rs`, sent as `layout` data).
  Small tiles go up to five across, rich cards two or three, long text two;
  rows come out even (six as three and three). Renderers drop to fewer as the
  space shrinks.
- IDs, dates, times and codes never split; a word never parts from the dash
  after it; long URLs and paths break only after their slashes; links and
  table cells don't hyphenate. Pack times and captions follow the same rules.
- Charts are drawn at up to three widths and the one nearest the space shows,
  so chart text stays 12 px or close to it from a phone tile to a wide column.
  Bar chart label columns fit their labels.
- Long table cells are marked, so on a phone short cells keep to one line and
  the table scrolls instead of crushing every column.
- Key/value lists with long values, and timelines, stack on a phone; a month
  calendar shows dots and lists its days under the grid (or names a shared
  label once).

On the web: badges and buttons are inline blocks (in a flex box every bold
word or kept-together ID became its own item and the spaces around it went
missing), buttons wrap long labels, headings and labels are balanced and
running text avoids a lone last word, inline code breaks rather than widen
the page, a lone badge in a cell stays a badge, sparklines in a table row
are compact, failed images show their description, and follow-up chips have
the normal corner radius.

On SwiftUI and Compose: the Columns plan, tiles as tall as the tallest in
their row, the same keep-together rules, square follow-up chips, and the
Compose fixes listed above.

## Still open

From the checker (web, after):

About one defect in ten answers is left on a phone:

- Headings and bold labels that still leave a word alone where balancing can't
  help (a 3-word title at a size where two of the words don't fit together).
- Codes longer than the space they get: a region list in a small caption
  ("ap-southeast-1"), a unit price in a stat tile ("$67.40/MWh"), a model
  name in the tile shown for a missing image ("WH-1000XM5").
- A model typo the format shows as text: an image link closed with ">"
  instead of ")" comes out as raw markup.
- One card whose chart labels sit 6 px from its edge.

On Compose, long URLs and codes in captions still split (QR payloads,
referral links, API paths): breaking them only at slashes needs invisible
break characters there, which would end up in copied text, so they're left.

What the checker can't see, from looking at the screenshots side by side:

- No real images or icons. OpenUI's answers use icons in headers and lists;
  ours are text and tiles only. Q6.
- Charts are static. OpenUI's show values on hover; ours don't. Q5.
- Tabs wrap to a second line on a phone instead of scrolling.
- A narrow bar chart cuts long category names.
- A stat tile keeps room for a two-line label when the row's labels are short.
- Model slips show as text, like a line wrapped in angle brackets
  (`<Total: 1,560 min ...>`); the format could drop those.
- SwiftUI has no automatic check, and OpenUI's Swift port can't be compared
  until it has one.

## ChatGPT comparison (needs screenshots)

ChatGPT's own components show up for some kinds of question, so these are
asked the way a person would, in the web app and the phone app, with a
screenshot of the whole answer each time:

1. What's the weather in Bengaluru this week?
2. Compare the iPhone 16, Pixel 9 and Galaxy S25 for me.
3. Quiz me on photosynthesis, five questions.
4. Show me how to make chicken parmesan, with a video.
5. Give me a 3-day plan for Lisbon with a map.
6. Our team standup: who's blocked and who hasn't posted? (paste the b2-standup brief)

The same six go through our pipeline as new briefs so all three can be put
side by side for Q10.
