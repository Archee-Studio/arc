#let short = sys.inputs.at("show", default: "full") == "short"
#let ink = luma(28)
#let faint = luma(105)
#let rule = 0.45pt + luma(165)
#let strong-rule = 0.8pt + luma(75)
#let tint = luma(242)
#let stripe = luma(252)
#let red = rgb("#b3261e")
#let red-bg = rgb("#fdf3f2")
#let red-edge = rgb("#e2b4b0")
#let align-mark = [$ & $].body.func()

#let ui = if data.lang == "vi" {
  (
    project: "Dự án",
    number: "Số tài liệu",
    revision: "Phiên bản",
    date: "Ngày",
    review: "Kiểm duyệt và phê duyệt",
    role: "Vai trò",
    person: "Họ và tên",
    sign: "Chữ ký",
    prepared: "Người thiết kế",
    checked: "Người kiểm tra",
    approved: "Người duyệt",
  )
} else {
  (
    project: "Project",
    number: "Document No.",
    revision: "Revision",
    date: "Date",
    review: "Review and approval",
    role: "Role",
    person: "Name",
    sign: "Signature",
    prepared: "Designed by",
    checked: "Checked by",
    approved: "Approved by",
  )
}

#let value(path, ..shown) = data.values.at(path, default: shown.pos().at(0, default: path))
#let cite(number) = [\[#number\]]
#let alarm(body) = text(fill: red, weight: "bold", body)

#let has-break(body) = {
  if type(body) != content { return false }
  let kind = body.func()
  if kind == linebreak or kind == align-mark { return true }
  if body.has("children") { return body.children.any(has-break) }
  if body.has("body") { return has-break(body.body) }
  false
}

#let split-math(body) = {
  if type(body) != content or not body.has("children") { return (body,) }
  let lines = ()
  let current = ()
  for child in body.children {
    if child.func() == linebreak {
      lines.push(current.join())
      current = ()
    } else if child.func() != align-mark {
      current.push(child)
    }
  }
  if current.len() > 0 { lines.push(current.join()) }
  lines
}

#let math-chunks(node, max-w) = {
  if type(node) != content { return (node,) }
  let fit-w = it => measure({ set text(size: 8.8pt); math.equation(block: false, math.display(it)) }).width <= max-w
  let wide-lr = it => it.func() == math.lr and not fit-w(it)
  if wide-lr(node) { return math-chunks(node.body, max-w) }
  if node.has("children") {
    let parts = ()
    let current = ()
    for child in node.children {
      if child.has("text") and child.text == ";" {
        current.push(child)
        parts.push(current.join())
        current = ()
      } else if wide-lr(child) {
        if current.len() > 0 { parts.push(current.join()); current = () }
        parts += math-chunks(child.body, max-w)
      } else {
        current.push(child)
      }
    }
    if current.len() > 0 { parts.push(current.join()) }
    let out = ()
    for p in parts {
      if fit-w(p) or not (type(p) == content and p.has("children")) {
        out.push(p)
      } else {
        let cur = ()
        for child in p.children {
          if cur.len() > 0 and child.has("text") and child.text in ("=", "+", "−") {
            out.push(cur.join())
            cur = (child,)
          } else {
            cur.push(child)
          }
        }
        if cur.len() > 0 { out.push(cur.join()) }
      }
    }
    return out
  }
  (node,)
}

#let wide-line(body, max-w) = {
  let eq = math.equation(block: true, body)
  if max-w <= 0pt { return eq }
  let full = measure(eq).width
  let target = max-w - 2pt
  if full <= target { return eq }
  let ratio = target / full
  if ratio >= 0.80 { return scale(ratio * 100%, reflow: true, eq) }
  let chunks = math-chunks(body, target)
  let piece = c => {
    let el = { set text(size: 8.8pt); math.equation(block: false, math.display(c)) }
    let w = measure(el).width
    let inner = if w > target { scale(target / w * 100%, reflow: true, box(el)) } else { el }
    box(inset: (y: 1.5pt), inner)
  }
  block(width: target, {
    set par(justify: false, leading: 0.65em)
    chunks.map(piece).join([ ])
  })
}

#let wide(it) = layout(size => {
  let target = size.width - 2pt
  let full = measure(it).width
  if target <= 0pt or full <= target { return it }
  let ratio = target / full
  if ratio >= 0.80 { return scale(ratio * 100%, reflow: true, it) }
  if it.func() != math.equation { return scale(ratio * 100%, reflow: true, it) }
  if not has-break(it.body) { return wide-line(it.body, size.width) }
  let lines = split-math(it.body)
  let out = ()
  for (at, line) in lines.enumerate() {
    let shift = if at == 0 { 0em } else { 1.4em }
    let item = wide-line(line, size.width - shift.to-absolute())
    out.push(if at == 0 { item } else { pad(left: shift, item) })
  }
  stack(spacing: 0.55em, ..out)
})

#let caption(word, number, title) = {
  if number == "" { title } else { [*#word #number.* #title] }
}

#let keep(rows, head, tail) = {
  let count = rows.len()
  let last = calc.max(head, count - tail)
  let span(many) = table.cell(rowspan: many, breakable: false, inset: 0pt, stroke: none)[]
  rows.enumerate().map(((at, row)) => {
    if at == 0 { row + (span(calc.min(head, count)),) }
    else if at < head { row }
    else if at == last { row + (span(count - last),) }
    else if at > last { row }
    else { row + (table.cell(inset: 0pt, stroke: none)[],) }
  })
}

#let plain-text(node) = {
  if type(node) == str { return node }
  if type(node) != content { return "" }
  if node.has("text") { return node.text }
  if node.has("children") { return node.children.map(plain-text).join("", default: "") }
  if node.has("body") { return plain-text(node.body) }
  ""
}

#let num-re = regex("^[−+\\-<>≥≤]?\\s*\\d+(?:[.,]\\d+)?(?:\\s*[·×]\\s*10[−+⁰¹²³⁴⁵⁶⁷⁸⁹]+)?(?:\\s*(?:%|°|mm|cm|m|km|N|kN|MPa|GPa|Pa|W|kW|MW|J|kJ|s|min|h|vg/\\s*ph|rpm|Hz|m/\\s*s|N·m|Nm|kN·m|kNm|N·mm|Nmm|kg|g|°C|K|rad|rad/s|mm²|mm³|mm⁴|cm²|cm³|cm⁴|N/mm²))?$")

#let numeric-col(rows, col) = {
  let seen = 0
  for row in rows {
    if col < row.len() {
      let s = plain-text(row.at(col)).replace("\u{2060}", "").trim()
      if s != "" and s != "\u{2013}" and s != "-" {
        seen += 1
        if s.match(num-re) == none { return false }
      }
    }
  }
  seen > 0
}

#let sheet(role: "plain", head: 2, tail: 3, number: "", title: "", columns: (), heads: (), ..rows) = {
  let cols = columns.len()
  let row-list = rows.pos()
  let last-row = row-list.len()
  let num-cols = range(cols).map(c => numeric-col(row-list, c))
  let col-align = x => {
    if x >= cols { left + horizon }
    else if role == "summary" and cols == 4 {
      if calc.even(x) { left + horizon } else { right + horizon }
    } else if num-cols.at(x) { right + horizon }
    else if x == 0 or columns.at(x) >= 4 { left + horizon }
    else { center + horizon }
  }
  let body = table(
    columns: columns.map(one => one * 1fr) + (0pt,),
    inset: (x: 5pt, y: 3.5pt),
    stroke: (x, y) => {
      if x >= cols { return none }
      let top = if y == 0 { strong-rule } else if y == 1 { 0.65pt + luma(90) } else { 0.3pt + luma(220) }
      let bottom = if y == last-row { strong-rule } else { none }
      (top: top, bottom: bottom, left: none, right: none)
    },
    fill: (x, y) => {
      if x >= cols { none }
      else if y == 0 { tint }
      else if cols >= 5 and calc.even(y) { stripe }
    },
    table.header(repeat: true, ..heads.map(head => strong(head)), table.cell(inset: 0pt, stroke: none)[]),
    align: (x, _) => col-align(x),
    ..keep(row-list, head, tail).flatten(),
  )
  let body-sized = if cols >= 5 { { set text(8.5pt, hyphenate: false); body } } else { body }
  if title != "" {
    block(sticky: true, above: 1.15em, below: 0.45em, breakable: false, width: 100%, align(center, figure(kind: table, supplement: none, numbering: none, gap: 0pt, caption: caption(data.words.table, number, title), [])))
  }
  block(above: 0pt, below: 0.9em, width: 100%, breakable: true, body-sized)
}

#let part(title) = heading(level: 1, title)
#let chapter(number, title) = {
  if data.chapters { pagebreak(weak: true) }
  heading(level: 1, [#data.words.chapter #number. #title])
}
#let section(number, title) = heading(level: 2, [#number #title])

#let legend(known) = {
  if known.len() > 0 {
    block(above: 0.25em, below: 0.7em, text(9pt, fill: luma(55))[#data.words.known #known.map(one => [#one.at(0): #one.at(1)]).join("; ").])
  }
}

#let step(title: "", sign: none, why: "", formula: none, known: ()) = {
  if short { return }
  if title != "" or why != "" {
    block(above: 0.9em, below: 0.35em, sticky: true)[#if title != "" [#strong(title)]#if title != "" and why != "" [: ]#why]
  }
  if formula != none {
    let top = if title != "" or why != "" { 0.2em } else { 0.45em }
    let bot = if known.len() > 0 { 0.35em } else { 0.55em }
    block(inset: (left: 1em, right: 0.2em), above: top, below: bot, width: 100%, {
      set par(leading: 0.65em)
      wide(formula)
    })
  }
  legend(known)
}

#let check(say: "", left: none, right: none, margin: "", verdict: "", pass: true) = {
  let edge = if pass { luma(90) } else { red }
  let stroke-style = if pass {
    (left: 1.2pt + edge, rest: none)
  } else {
    (left: 2pt + red, rest: 0.35pt + red-edge)
  }
  let fill-color = if pass { none } else { red-bg }
  let pad = if pass { (left: 8pt, right: 2pt, y: 3.5pt) } else { (x: 8pt, y: 5.5pt) }
  block(
    width: 100%,
    above: if pass { 0.35em } else { 0.5em },
    below: if pass { 0.45em } else { 0.6em },
    inset: pad,
    stroke: stroke-style,
    fill: fill-color,
    breakable: false,
  )[
    #set par(justify: false)
    #say
    #v(0.1em)
    #grid(
      columns: (1fr, auto),
      column-gutter: 1em,
      align: (start + horizon, end + horizon),
      [#left #right],
      [
        #if margin != "\u{2013}" { text(9pt, fill: faint)[#data.words.margin: #margin]; h(0.8em) }
        #if pass { strong(verdict) } else { alarm(verdict) }
      ],
    )
  ]
}

#let choice(title: "", by: [], ..rows) = {
  let rows = rows.pos()
  if short and rows.len() > 0 { return }
  [#emph(title): #by]
  if rows.len() > 0 {
    if by != [] [: ]
    rows.map(one => [#one.at(1) #one.at(0)#if one.at(0) != [] [ \= ]#one.at(2)]).join("; ")
  }
  parbreak()
}

#let picture(number, title, body) = figure(kind: image, placement: none, supplement: none, numbering: none, caption: caption(data.words.figure, number, title), body)
#let gap(body) = block(width: 100%, above: 0.45em, below: 0.55em, inset: (left: 8pt, right: 4pt, y: 4pt), stroke: (left: 1.5pt + luma(110), rest: none), fill: none, breakable: false, text(9.5pt, fill: luma(55), body))
#let sources(..all) = for (index, one) in all.pos().enumerate() [#cite(index + 1) #one #parbreak()]

#let cell-text(value) = {
  if type(value) == array {
    value.map(one => str(one).trim()).filter(one => one != "").join(", ")
  } else {
    value
  }
}

#let signoff-rows() = {
  let rows = data.people.map(((role, name)) => (role, cell-text(name), "", ""))
  let seen = data.people.map(((role, _)) => role)
  for role in (ui.prepared, ui.checked, ui.approved) {
    if not seen.contains(role) { rows.push((role, "", "", "")) }
  }
  rows
}

#let front() = {
  set par(justify: false)
  if data.organisation != "" {
    line(length: 100%, stroke: 1.2pt + ink)
    v(0.55em)
    align(center, text(10.5pt, fill: luma(60), tracking: 0.1em, upper(data.organisation)))
    if data.department != "" {
      v(0.2em)
      align(center, text(9pt, fill: faint, data.department))
    }
    v(0.45em)
    line(length: 100%, stroke: 0.4pt + luma(180))
  } else if data.department != "" {
    line(length: 100%, stroke: 1.2pt + ink)
    v(0.45em)
    align(center, text(9.5pt, fill: luma(60), data.department))
    v(0.4em)
    line(length: 100%, stroke: 0.4pt + luma(180))
  } else if data.number != "" {
    line(length: 100%, stroke: 1.2pt + ink)
    v(0.4em)
    align(center, text(9pt, fill: faint, tracking: 0.12em, upper(data.number)))
    v(0.35em)
    line(length: 100%, stroke: 0.4pt + luma(180))
  }
  v(0.8fr)
  align(center)[
    #text(10.5pt, fill: faint, tracking: 0.14em, upper(data.words.report))
    #v(0.9em)
    #line(length: 48mm, stroke: 0.8pt + ink)
    #v(1.1em)
    #par(leading: 0.65em, text(23pt, fill: ink, weight: "bold", data.name))
    #if data.about != "" {
      v(0.9em)
      box(width: 82%, text(11.5pt, fill: luma(70), data.about))
    }
  ]
  v(1.2fr)
  let facts = (
    (ui.project, data.project),
    (ui.number, data.number),
    (ui.revision, data.revision),
    (ui.date, data.date),
  ).filter(((_, value)) => value != "")
  if facts.len() > 0 {
    table(
      columns: (30%, 70%),
      inset: (x: 8pt, y: 5pt),
      stroke: (x, y) => (
        top: if y == 0 { strong-rule } else { 0.4pt + luma(200) },
        bottom: if y == facts.len() - 1 { strong-rule } else { none },
        left: none,
        right: none,
      ),
      align: (left + horizon, left + horizon),
      ..facts.map(((label, value)) => (text(9pt, fill: faint, strong(label)), text(9.5pt, fill: ink, value))).flatten(),
    )
    v(1.2em)
  }
  let rows = signoff-rows()
  block(above: 0pt, below: 0.35em, text(8.5pt, fill: faint, tracking: 0.08em, upper(strong(ui.review))))
  table(
    columns: (26%, 30%, 26%, 18%),
    rows: (auto,) + (2.3em,) * rows.len(),
    inset: (x: 7pt, y: 5pt),
    fill: (_, y) => if y == 0 { tint },
    stroke: (x, y) => (
      top: if y == 0 { strong-rule } else if y == 1 { 0.7pt + luma(95) } else { 0.4pt + luma(195) },
      bottom: if y == rows.len() { strong-rule } else { none },
      left: if x == 0 { none } else { 0.3pt + luma(215) },
      right: none,
    ),
    align: (left + horizon, left + horizon, left + horizon, center + horizon),
    table.header(
      text(8.5pt, strong(ui.role)),
      text(8.5pt, strong(ui.person)),
      text(8.5pt, strong(ui.sign)),
      text(8.5pt, strong(ui.date)),
    ),
    ..rows.map(((role, name, sign, date)) => (
      text(9pt, role),
      text(9pt, name),
      text(9pt, sign),
      text(9pt, date),
    )).flatten(),
  )
  v(0.9em)
  line(length: 100%, stroke: strong-rule)
  pagebreak(weak: true)
}

#let lists() = {
  counter(page).update(1)
  show outline.entry: set block(below: 0.3em)
  show outline.entry.where(level: 1): it => {
    v(0.45em, weak: true)
    strong(it)
  }
  show outline.entry.where(level: 2): set text(9.5pt)
  outline(title: data.words.contents, depth: 2)
  context if query(figure.where(kind: table)).len() > 0 {
    v(0.9em)
    show outline.entry: set text(9.5pt)
    outline(title: data.words.tables, target: figure.where(kind: table))
  }
  context if query(figure.where(kind: image)).len() > 0 {
    v(0.9em)
    show outline.entry: set text(9.5pt)
    outline(title: data.words.figures, target: figure.where(kind: image))
  }
  pagebreak(weak: true)
}

#let banner() = {
  set par(justify: false)
  let tag = if data.layout == "brief" { data.words.brief } else if data.layout == "compliance" { data.words.compliance } else { data.words.report }
  let meta = (data.organisation, data.department, data.number, data.revision, data.date).filter(one => one != "")
  line(length: 100%, stroke: 1.2pt + ink)
  v(0.35em)
  align(center, text(8.5pt, fill: faint, tracking: 0.12em, upper(tag)))
  v(0.25em)
  align(center, text(17pt, fill: ink, weight: "bold", data.name))
  if data.about != "" {
    v(0.2em)
    align(center, text(10pt, fill: luma(70), data.about))
  }
  if meta.len() > 0 {
    v(0.25em)
    align(center, text(8.5pt, fill: faint, meta.join("  ·  ")))
  }
  v(0.35em)
  line(length: 100%, stroke: strong-rule)
  v(0.5em)
}

#let dossier(body) = {
  set document(title: data.name)
  let running-right = (data.revision, data.date).filter(one => one != "").join("  ·  ")
  set page(
    paper: "a4",
    margin: (x: 22mm, y: 22mm),
    header-ascent: 32%,
    footer-descent: 32%,
    numbering: "1",
    header: context {
      if (not data.cover or here().page() > 1) and (data.number != "" or running-right != "") {
        set text(8pt, fill: faint)
        grid(columns: (1fr, auto), align: (left, right), data.number, running-right)
        v(0.2em)
        line(length: 100%, stroke: 0.35pt + luma(205))
      }
    },
    footer: context {
      if not data.cover or here().page() > 1 {
        set text(8pt, fill: faint)
        line(length: 100%, stroke: 0.35pt + luma(205))
        v(0.25em)
        let fmt = page.numbering
        let shown = if fmt == "i" { counter(page).display("i") } else { counter(page).display("1 / 1", both: true) }
        grid(columns: (1fr, auto), align: (left, right), data.name, shown)
      }
    },
  )
  set text(11pt, fill: ink, lang: data.lang, font: ("Times New Roman", "Libertinus Serif"))
  show math.equation: set text(font: ("STIX Two Math", "New Computer Modern Math"))
  set par(justify: true)
  set table(inset: (x: 5pt, y: 3.5pt), stroke: rule)
  show table: set text(9pt, hyphenate: false)
  show table: set par(justify: false)
  show figure.where(kind: table): set figure.caption(position: top)
  show figure.where(kind: image): set block(breakable: false, above: 1.0em, below: 1.0em)
  show heading: set block(sticky: true, above: 1.35em, below: 0.65em)
  show heading.where(level: 1): it => {
    v(1.5em, weak: true)
    block(above: 0pt, below: 0.75em, sticky: true, width: 100%)[
      #block(above: 0pt, below: 0.25em, it)
      #line(length: 100%, stroke: 0.6pt + luma(160))
    ]
  }
  show math.equation.where(block: true): set align(left)
  if data.cover {
    front()
    set page(numbering: "i")
    lists()
    set page(numbering: "1")
    counter(page).update(1)
  } else {
    banner()
  }
  body
}
