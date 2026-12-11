// Fixed, trusted template. It only lays out text that the server has already localized and formatted; the data is
// read as a JSON file and every value is inserted as plain text. Nothing from it is ever evaluated as Typst code.
#let d = json("data.json")
#set document(title: d.title, author: "Keyala", keywords: ("usage statement",))
#set page(
  paper: "a4",
  margin: (x: 14mm, top: 16mm, bottom: 18mm),
  footer: context [
    #set text(7pt, fill: luma(110))
    #d.footer #h(1fr) #counter(page).display() / #counter(page).final().first()
  ],
)
#set text(font: d.fonts, size: 9pt, lang: d.lang, region: d.region)
#set par(leading: 0.55em)
#show heading.where(level: 1): set text(17pt, weight: "bold")
#show heading.where(level: 2): set text(11pt, weight: "bold")
#show heading: set block(above: 1.3em, below: 0.6em)

= #d.title
#text(fill: luma(90))[#d.subtitle]

#block(stroke: 1.2pt + rgb("#b3261e"), fill: rgb("#fdf1f0"), inset: 8pt, radius: 3pt, width: 100%)[
  #text(weight: "bold", size: 10pt)[#d.disclaimer]
]
#v(4pt)

#grid(
  columns: (34%, 1fr),
  row-gutter: 5pt,
  ..d.meta.flatten().map(c => [#c]),
)

#if d.provisional != none [
  #block(fill: luma(240), inset: 7pt, radius: 3pt, width: 100%)[#d.provisional]
]

== #d.summary_title
#grid(
  columns: (1fr, auto),
  row-gutter: 5pt,
  column-gutter: 10pt,
  ..d.summary.flatten().enumerate().map(((i, c)) => if calc.odd(i) { align(right)[#c] } else { [#c] }),
)

== #d.notes_title
#for n in d.notes [
  - #n
]

== #d.detail_title
#table(
  columns: d.widths.map(w => w * 1fr),
  align: d.aligns.map(a => if a == "r" { right } else { left }),
  stroke: (x, y) => if y == 0 { (bottom: 0.7pt) } else { (bottom: 0.2pt + luma(200)) },
  inset: (x: 3pt, y: 3.5pt),
  table.header(..d.columns.map(c => [*#c*])),
  ..d.rows.flatten().map(c => [#c]),
)

== #d.hash_title
#d.hash_note
#block(breakable: false)[#text(font: "DejaVu Sans Mono", size: 8pt)[#d.csv_sha256]]
