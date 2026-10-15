# Quality audit (Q1 to Q4)

How our answers look next to OpenUI's on the web, SwiftUI and Compose, what
was wrong, what changed and what's still open. Every number here comes from
a result file in this folder; the scoreboard reads the same files.

## What was checked

- 177 answer pairs, ours and OpenUI's chat library for the same brief and
  model (Nemotron 3 Ultra): 45 of the 46 regular briefs once each (the
  provider failed on b5-disaster for OpenUI), 10 regular briefs twice from
  the v0.3 run, and the 7 packs' 8 briefs twice each.
- Two widths everywhere: 390 (a phone) and 760 (a chat column), px on the web,
  points on SwiftUI, dp on Compose.
- Web (`run.mjs`, `check.js`): both renderers in Chrome, nothing loaded from
  outside the page. The checker looks for: the page scrolling sideways,
  things past the answer's edge, clipped text, IDs and words broken inside,
  text under 11 px (chart text included), chart labels drawn over each
  other, runs of under 16 characters a line, one word alone on a heading's
  last line, text within 8 px of a card's edge, a lone card on a last row,
  and cards of uneven height side by side. axe's color-contrast rule runs
  too and is counted on its own.
- Compose (`bench/compose/.../Check.kt`): the same kinds, read from the
  semantics tree and each text's layout. Chart labels are drawn on a canvas,
  outside the tree, so they aren't checked there.
- SwiftUI (`bench/native/check.mjs`, `nativecheck`): SwiftUI doesn't expose
  its text layout, so each screenshot is read with Apple's Vision and the
  lines it finds are checked against the answer's own text: IDs and words
  split across lines, ellipses the answer didn't write, text cut off at the
  window's edge, paragraphs under 16 characters a line. The same check runs
  on OpenUI's Swift port. Text size isn't checked: these are macOS renders,
  and macOS sizes its text styles smaller than iOS.
- Themes: our answers again in the dark and grayscale palettes on all three.
- ChatGPT: not yet. It needs screenshots taken by using ChatGPT normally (see
  the end of this file).

"Before" is f04a600, the commit before this work; "after" is this commit.
Both are checked by the same final checkers.

## Web

| | before | after | OpenUI |
|---|---|---|---|
| Defects per answer, 390 px | 2.80 | 0.07 | 0.69 |
| Defects per answer, 760 px | 1.36 | 0.02 | 0.31 |
| Clean answers, 390 px | 93 | 167 | 124 |
| Clean answers, 760 px | 126 | 174 | 146 |
| Answers with low-contrast text | 0 | 0 | 177 |

OpenUI fails axe's contrast rule on every answer (2,941 elements at
390 px), counted on its own and left out of the defects above.

## Compose

| | before | after |
|---|---|---|
| Defects per answer, 390 dp | 2.84 | 0.05 |
| Defects per answer, 760 dp | 1.49 | 0.05 |
| Clean answers, 390 dp | 101 | 170 |
| Clean answers, 760 dp | 141 | 170 |

OpenUI has no Compose renderer to compare with.

## SwiftUI

| | ours | OpenUI's Swift port |
|---|---|---|
| Defects per answer, 390 pt | 0.07 | 0.11 |
| Defects per answer, 760 pt | 0.05 | 0.16 |
| Clean answers, 390 pt | 166 of 177 | 163 of 177 |
| Clean answers, 760 pt | 169 of 177 | 161 of 176 |
| Answers that crashed the renderer | 0 | 1 |

## Light, dark and mono

The palettes come from one file, `spec/tokens.json`, and a test checks every
text color against every background it is drawn on in all three (WCAG AA,
4.5:1). It found grayscale's danger color drawn white on white, and black
on its own tint. axe on every answer in each palette then found heatmap
cells too dark for their text in dark and grayscale; each palette now has
its own strongest heatmap tint (a token, tested the same way). All fixed.

Defects per answer and contrast, ours, in each palette (layout doesn't change with color, so the numbers match across themes unless a palette hides something):

| Ours | 390 | 760 | Low-contrast answers |
|---|---|---|---|
| Web, light | 0.07 | 0.02 | 0 of 177 |
| Web, dark | 0.07 | 0.02 | 0 of 177 |
| Web, mono | 0.07 | 0.02 | 0 of 177 |
| Compose, light | 0.05 | 0.05 | token test |
| Compose, dark | 0.05 | 0.05 | token test |
| Compose, mono | 0.05 | 0.05 | token test |
| SwiftUI, light | 0.07 | 0.05 | token test |
| SwiftUI, dark | 0.08 | 0.02 | token test |
| SwiftUI, mono | 0.08 | 0.03 | token test |

## What was wrong, by how often it happened

Web, ours, both widths together, before and after, with OpenUI's for scale:

| Defect | before | after | OpenUI |
|---|---|---|---|
| IDs, dates and codes split | 372 | 2 | 37 |
| text under 11 px (mostly chart labels) | 186 | 0 | 0 |
| runs of under 16 characters a line | 108 | 3 | 12 |
| one word alone on a heading's last line | 29 | 7 | 0 |
| words split without a hyphen | 16 | 1 | 2 |
| the page scrolling sideways | 8 | 0 | 18 |
| something past the answer's edge | 8 | 0 | 26 |
| text within 8 px of a card's edge | 5 | 2 | 7 |
| chart labels drawn over each other | 4 | 0 | 0 |
| text cut off | 0 | 0 | 75 |

On Compose the most common were avatar names drawn inside the 40 dp circle
when no image loader was set (a letter a line), rows of two texts where the
first took all the width (a select's arrow, a follow-up's arrow, a
citation's source line), fixed-width time columns too narrow for
"09:00–09:30", calendar days too narrow for their labels, titles stranding
their last word (desktop Compose ignores `LineBreak.Heading`), and cells in
a Columns row capped at an intrinsic height that came in short.

On SwiftUI: text cut off with an ellipsis where a fixed height or a grid
cell kept it from wrapping (badges, buttons, summaries, cart items, funnel
labels, key/value values, agenda rows), pack cells showing `**bold**`
markers, and code blocks wrapping and splitting IDs.

Found by looking rather than by the checkers: every Code block in our
answers rendered as a paragraph (the model never fences code inside
`<Code>`), and a horizontal bar chart with ten rows drew its labels over each
other on a phone (the web checker now looks for that too).

## What changed

In the core, so every platform gets it:

- Columns are planned from their content: the most cells a row holds and the
  narrowest a cell may get (`rust/core/src/layout.rs`, sent as `layout` data).
  Small tiles go up to five across, rich cards two or three, long text two;
  rows come out even (six as three and three).
- IDs, dates, times and codes never split; a word stays with the dash after
  it; long URLs and paths break only after their slashes; links and table
  cells don't hyphenate. Pack times, captions and subtitles follow the same
  rules.
- Code and Diff keep their code exactly as written, fenced or not, and send
  the lines as data (docs pack 0.2; the prompt text is unchanged).
- The inline parser is exposed (`hui_inline`, JNI `parseInline`) so pack
  cells on SwiftUI and Compose parse bold, code and links like content.
- Charts are drawn at up to three widths and the one nearest the space shows;
  horizontal bar charts are as tall as their rows need and wrap long labels.
- Phone layouts: wide tables scroll with short cells on one line, key/value
  lists with long values and timelines stack, calendars show dots and list
  their days, tab names scroll in one row.
- Design tokens (Q4): `spec/tokens.json` generates `render/tokens.css`,
  `Tokens.swift` and `Tokens.kt`; colors, type scale, spacing, corners and
  motion come from it on every platform, with a grayscale palette on all
  three. The face is each platform's own interface font (SF Pro, Roboto,
  Segoe UI): the answers live inside someone else's app, so they match its
  chrome, cost no download and load nothing from a font host; numbers use
  tabular figures. Apple keeps Dynamic Type styles so text follows the
  reader's size setting.

On the web: badges and buttons are inline blocks (in a flex box every bold
word or kept-together ID became its own item and the spaces around it went
missing), buttons wrap long labels, headings and labels are balanced and
running text avoids a lone last word and keeps to about 70 characters a
line, inline code breaks rather than widen the page, a lone badge in a cell
stays a badge, sparklines in a table row are compact, failed images show
their description, follow-up chips have the normal corner radius.

On SwiftUI and Compose: tiles as tall as the tallest in their row, the same
keep-together rules, time columns sized to their labels, calendar phone
mode, rows that never squeeze a part to nothing, text that wraps instead of
being cut off, code on one line in a sideways scroll, square follow-up
chips. Compose balances titles itself and hyphenates running text where the
platform can.

## Still open

Web, 15 defects across both widths and 177 answers:

- 7 headings or bold labels that still leave a word alone where balancing
  can't help (a three-word title at a size where two of its words don't fit
  together on a phone).
- 5 from one answer whose image link the model closed with ">" instead of
  ")": the raw link shows as text.
- 2 cramped captions on missing-image tiles and stat notes, 1 chart sitting
  6 px from its card's edge.

SwiftUI, 20 defects across both widths:

- 12 texts still cut off with an ellipsis: step titles and a few chart and
  pack labels where a SwiftUI container gives them one line. Next to fix.
- 4 long codes and URLs split in captions, 2 texts touching the window
  edge, 2 others.

Compose, 18 defects: long URLs, QR payloads and codes in captions (breaking
them only at slashes needs invisible break characters, which would end up
in copied text), and two cramped key/value captions.


What the checkers can't see, from looking at the screenshots:

- No real images or icons. OpenUI's answers use icons in headers and lists;
  ours are text and tiles only. Q6.
- Charts are static. OpenUI's show values on hover; ours don't. Q5.
- Model slips show as text: an image link closed with ">" instead of ")"
  comes out as raw markup, and a line wrapped in angle brackets
  (`<Total: 1,560 min ...>`) shows as typed.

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
