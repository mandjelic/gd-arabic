# SPDX-License-Identifier: GPL-3.0-or-later
"""Use the GoldenDict that runs in the sandbox, and see what it shows and sends."""
import json
import os
import re
import subprocess
import time

from cdp import CDP

LOGS = "/tmp/sb/logs"

PAGE = """(() => {
  const texts = selector => Array.from(document.querySelectorAll(selector), element => element.innerText);
  return {
    title: document.title,
    url: decodeURIComponent(location.href),
    blocks: Array.from(document.querySelectorAll('.gdarticle'), block => ({
      id: block.id.replace('gdfrom-', ''),
      name: block.querySelector('.gddicttitle').innerText,
      text: block.querySelector('.gdarticlebody').innerText.trim(),
    })),
    suggestions: texts('.gdspellsuggestion'),
    morphology: texts('.gdmorphology'),
  };
})()"""


def one(selector):
    """The first element of the page with this CSS selector, as the methods of GD take it."""
    return f"document.querySelector({json.dumps(selector)})"


class GD:
    """The page that GoldenDict shows. An element of it is given as a JavaScript expression."""

    def __init__(self):
        self.cdp = CDP()
        self.cdp.wait_for_pages()
        self.attach()

    def attach(self):
        """Connect to the page anew."""
        pages = self.cdp.pages()
        self.cdp.connect(next((page for page in pages if page["url"].startswith("gdlookup")), pages[0]))

    def js(self, expression):
        return self.cdp.eval(expression)

    def new_page(self, action, timeout=30):
        """Do something that opens a page, and wait until the page is there and does not grow any more."""
        self.js("window.oldPage = true")
        action()
        end, last = time.monotonic() + timeout, None
        while time.monotonic() < end:
            time.sleep(0.4)
            try:
                state = self.js("[window.oldPage, document.readyState, document.body?.innerText.length]")
            except (RuntimeError, OSError):  # The old page is gone, and the new one is not there yet.
                continue
            if state[0] is None and state[1] == "complete" and state == last:
                return
            last = state
        raise TimeoutError("GoldenDict did not open a new page")

    def lookup(self, word, group):
        """Look a word up as a user of the command line does: a second GoldenDict hands it to the first."""
        call = ["goldendict", "-g", group, word]
        self.new_page(lambda: subprocess.run(call, capture_output=True, timeout=60, check=True))

    def page(self):
        return self.js(PAGE)

    def html(self, identity):
        """The HTML in the block of a dictionary."""
        return self.js(one(f"#gd-{identity}") + ".innerHTML")

    def middle(self, element):
        """Bring an element into view, and return where its middle is in the window of the page."""
        place = self.js(f"""(element => {{
          if (!element) return null;
          element.scrollIntoView({{block: 'center'}});
          const box = element.getBoundingClientRect();
          return [box.left + box.width / 2, box.top + box.height / 2];
        }})({element})""")
        if place is None:
            raise LookupError(f"the page has no {element}")
        return place

    def click(self, element):
        """Click an element with the left button. A link in it opens a page: see `new_page`."""
        x, y = self.middle(element)
        for kind in ("mouseMoved", "mousePressed", "mouseReleased"):
            button = {} if kind == "mouseMoved" else {"button": "left", "clickCount": 1}
            self.cdp.call("Input.dispatchMouseEvent", type=kind, x=x, y=y, **button)

    def follow(self, element):
        """Click a link that opens a page."""
        self.new_page(lambda: self.click(element))


def read_jsonl(path):
    return [json.loads(line) for line in read_lines(path)]


def read_lines(path):
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8", errors="replace") as log:
        return log.read().splitlines()


class Tail:
    """What was added to a log since the last look."""

    def __init__(self, path, read=read_jsonl):
        self.path, self.read, self.seen = path, read, len(read(path))

    def new(self, wait_for=0, timeout=10):
        """The new entries. It waits until there are at least so many of them, but not for ever."""
        end = time.monotonic() + timeout
        while True:
            entries = self.read(self.path)
            if len(entries) - self.seen >= wait_for or time.monotonic() > end:
                new, self.seen = entries[self.seen:], len(entries)
                return new
            time.sleep(0.2)


def brief(page):
    """A page without its long texts. The entries are those that the tags `ART[…]` name."""
    blocks = [
        {"id": block["id"], "name": block["name"], "entries": re.findall(r"ART\[([^\]]+)\]", block["text"])}
        for block in page["blocks"]
    ]
    return {**{key: page[key] for key in ("title", "url", "suggestions", "morphology")}, "blocks": blocks}


def save(name, data):
    with open(f"{LOGS}/{name}.json", "w", encoding="utf-8") as file:
        json.dump(data, file, ensure_ascii=False, indent=1)
