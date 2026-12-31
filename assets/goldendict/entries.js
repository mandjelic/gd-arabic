// SPDX-License-Identifier: GPL-3.0-or-later
// Only emitted for a selected dictionary form in a sentence. Work with the dictionary's own
// DOM nodes so links, audio, language and text selection survive. No network or stored state.
(() => {
  const script = document.currentScript;
  const panel = script?.parentElement.querySelector('.gd-arabic');
  const lemma = panel?.querySelector('.gda-main .gda-lemma')?.textContent;
  if (!lemma) return;
  const { role, number, root } = script.dataset;

  // The final case ending is optional. Compare marks where both sources supply them. In particular
  // a form without sukun in the contemporary dictionary can still match one written with sukun.
  const normal = s => s.normalize('NFC').replace(/ٱ/g, 'ا').replace(/([ً-ِ])ّ/gu, 'ّ$1')
    .replace(/[ـ\u200b-\u200f\u202a-\u202e]/g, '');
  const bare = s => normal(s).replace(/\p{M}|\s/gu, '');
  const letters = s => normal(s).replace(/[ً-ِ]+$/u, '').match(/\p{L}\p{M}*/gu) || [];
  const key = bare(lemma);
  const parts = letters(lemma);
  const first = s => normal(s || '').match(/[ء-غف-ي][ء-غف-يً-ْٰ]*/u)?.[0] || '';
  function compatible(heading) {
    if (bare(heading) !== key) return false;
    const other = letters(heading);
    if (parts.length !== other.length) return false;
    return parts.every((part, i) => {
      const a = part.match(/[َُِْ]/u)?.[0], b = other[i].match(/[َُِْ]/u)?.[0];
      if (a && b && a !== b) return false;
      // A printed shadda is significant even where neither text has a case ending (أبّ vs أَب).
      // A dictionary that leaves the letter unmarked may simply have omitted it.
      if (part.includes('ّ') === other[i].includes('ّ')) return true;
      return part.includes('ّ') && !a && !b;
    });
  }

  function category(label) {
    if (/^(name|proper (noun|name))$/i.test(label)) return 'name';
    if (/^(verb|v)$/i.test(label)) return 'verb';
    if (/^(noun|adjective|adj|n)$/i.test(label)) return 'nominal';
    return '';
  }

  function article(node) {
    if (node.matches('.sdct_headwords')) {
      const body = node.nextElementSibling;
      if (!body?.matches('.sdct_h, .sdct_m')) return;
      const label = body.querySelector('font[color="#000000"]')?.textContent
        || body.children[1]?.textContent?.match(/^(?:[A-Z] )?(proper noun|adjective|verb|noun)\b/i)?.[1];
      return { nodes: [node, body], heading: first(node.textContent), kind: category(label) };
    }
    if (node.matches('.dsl_article')) {
      const head = node.querySelector('.dsl_headwords');
      if (!head) return;
      const printed = first(node.querySelector('.dsl_definition .dsl_lang[lang="ar"]')?.textContent);
      const heading = first(head.textContent);
      return { nodes: [node], heading: bare(printed) === bare(heading) ? printed : heading, dsl: true };
    }
    if (!node.matches('.mdict')) return;
    const term = node.querySelector('.entry .headword-term');
    if (term) {
      const tag = node.querySelector('.entry-body > .definition-tag-list > [data-category="partOfSpeech"]');
      const heading = first(term.querySelector('rt')?.textContent || term.textContent);
      return { nodes: [node], heading, kind: category(tag?.dataset.details) };
    }
    // Lane and Salmoné put the index spelling before the printed reading. The same article
    // can be indexed under both اسم and اِسْمٌ. Some Salmoné index lines end in a bracket.
    const m = node.firstChild?.nodeType === Node.TEXT_NODE &&
      node.firstChild.data.match(/^(\s*([ء-غف-يً-ْٰٱ]+)(?:[ \t]+\[)?\s+)([ء-غف-يً-ْٰٱ]+)/u);
    if (m && bare(m[2]) === bare(m[3])) return { nodes: [node], heading: m[3], index: m[1] };
  }

  function modernEntries(body) {
    // Some editions nest each record inside the preceding one. Only move the actual definition
    // divs, leaving styles and the complete root index in the original article.
    const headings = body.querySelectorAll('gd-section-body > div > font[id="md"]');
    return Array.from(headings, head => {
      const div = head.parentElement;
      const radicals = div.textContent.match(/^\s*\[([ء-غف-ي ]+)\]/u)?.[1];
      const heading = first(head.textContent);
      const after = head.nextSibling?.textContent?.trim() || '';
      const nominal = head.nextElementSibling?.matches('font[color="brown"]') &&
        /^\[(مفرد|جمع|مثنى|مُثنّى)/u.test(head.nextElementSibling.textContent);
      // A past form followed by its imperfect, e.g. طالبَ يُطالِب, is a verb.
      const verb = /َ$/u.test(heading) && /^ي[َُِ]/u.test(after);
      const kind = nominal ? 'nominal' : verb ? 'verb' : '';
      return { nodes: [div], heading, kind, radicals: radicals && bare(radicals) };
    });
  }

  function rank(entry) {
    if (!entry.heading || !compatible(entry.heading)) return 0;
    if (root && entry.radicals && entry.radicals !== root) return 0;
    if (entry.kind === 'name' && number === 'plural' && role !== 'name') return 0;
    // Some dictionaries label names as ordinary nouns. A matching reading (e.g. مُحَمَّد)
    // is still useful there, but a specifically labelled name outranks it.
    if (role === 'name' && entry.kind === 'nominal') return 1;
    if (entry.kind && entry.kind !== role) return 0;
    // A DSL key is often unmarked, with the real citation form at the start of the article.
    // Prefer a marked match when one exists. Keep equally supported senses together.
    if (entry.dsl && (role === 'verb' || /[ً-ْ]/u.test(lemma))) {
      return /[ً-ْ]/u.test(entry.heading) ? 2 : 1;
    }
    return entry.kind ? 2 : 1;
  }

  // GoldenDict exports innerText without the dictionary's direction rule. The Arabic index
  // would make Anki lay out the English paragraph from the right. Carry the direction across
  // in a non-selectable mark and leave the source text and links alone.
  function keepEnglishDirection(entry) {
    if (!entry.index) return;
    const node = entry.nodes[0];
    const start = node.textContent.slice(0, 512);
    const english = start.match(/[a-z]/gi)?.length || 0;
    const arabic = start.match(/[ء-غف-ي]/gu)?.length || 0;
    if (english <= arabic && !/\bsee art\./i.test(start)) return;
    const mark = document.createElement('span');
    mark.style.userSelect = 'none';
    mark.textContent = '\u200e';
    node.prepend(mark);
  }

  function arrange(body) {
    if (body.contains(panel) || body.querySelector('.gda-other')) return;
    const modern = modernEntries(body);
    const rows = modern.length ? modern : Array.from(body.children, article).filter(Boolean);
    const scores = rows.map(rank);
    const top = Math.max(0, ...scores);
    if (!top) return;
    // Aliases can produce the exact same article twice. Keep its second copy accessible,
    // without sending it twice to Anki. Distinct definitions and links are never merged.
    const seen = new Set();
    const best = new Set(rows.filter((row, i) => {
      if (scores[i] !== top) return false;
      const html = row.nodes.map(n => n.outerHTML).join('');
      // Compare the complete article including markup and links, except for the index line.
      // Leave both original DOM nodes intact for manual selections.
      const identity = row.index ? html.replace('>' + row.index, '>') : html;
      if (seen.has(identity)) return false;
      seen.add(identity);
      return true;
    }));
    best.forEach(keepEnglishDirection);
    // An unrecognised edition or a dictionary which only answers the root stays usable as-is.
    if (best.size === rows.length) return;
    const other = document.createElement('details');
    other.className = 'gda-other';
    const summary = document.createElement('summary');
    // Anki's automatic export uses innerText even if this fold is open or the entire dictionary
    // is collapsed. The separator lets the router stop here. Selected text has no separator.
    summary.textContent = '\u2063\u2062\u2063Other meanings';
    other.append(summary);
    if (modern.length) {
      const original = [...body.children];
      for (const entry of best) body.append(...entry.nodes);
      other.append(...original);
    } else {
      for (const entry of rows) {
        if (!best.has(entry)) other.append(...entry.nodes);
      }
    }
    body.append(other);
  }

  // GoldenDict streams the articles in order. Do this once after the final one arrives.
  const ready = () => document.querySelectorAll('.gdarticle .gdarticlebody[id^="gd-"]').forEach(arrange);
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', ready, {once: true});
  else ready();
})();
