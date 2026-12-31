# SPDX-License-Identifier: GPL-3.0-or-later
"""Create the note type of the Arabic cards in Anki.

Anki has to be open, and it needs the add-on AnkiConnect. If there is a note type with this name already, it stays as
it is.
"""
import argparse
import http.client
import json
import pathlib
import sys
import urllib.request

FIELDS = ["Word", "Sentence", "Gloss", "Definition", "Root", "Info", "Audio", "SentenceAudio", "Thumbnail"]


def request(action, **params):
    return {"action": action, "version": 6, "params": params}


def ask(url, body):
    """Send a request to AnkiConnect and return its result."""
    try:
        message = urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type": "application/json"})
        # Anki runs on this computer, so the proxy that the environment may name is not asked.
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        with opener.open(message, timeout=10) as response:
            answer = json.load(response)
    except (OSError, ValueError, http.client.HTTPException) as error:
        sys.exit(f"Can't reach AnkiConnect at {url}. Is Anki open? ({error})")
    if answer["error"] is not None:
        sys.exit(f"AnkiConnect says: {answer['error']}")
    return answer["result"]


def shows_on_front(front, field):
    """Match the two lookup modes checked by setup-anki, including nested sections."""
    sections = []
    shown = False
    for part in front.split("{{")[1:]:
        tag, end, _ = part.partition("}}")
        if not end:
            return False
        tag = tag.strip()
        if tag.startswith(("#", "^")):
            name = tag[1:]
            present = name == "Word" or (name == "Sentence" and field == "Sentence")
            active = name in ("Word", "Sentence") and present == tag.startswith("#")
            sections.append((name, active))
        elif tag.startswith("/"):
            if not sections or sections.pop()[0] != tag[1:]:
                return False
        elif tag.removeprefix("text:") == field and all(active for _, active in sections):
            shown = True
    return shown and not sections


def compatible(card):
    front, back = card.get("Front", ""), card.get("Back", "")
    return (shows_on_front(front, "Sentence") and shows_on_front(front, "Word")
            and all(tag in back for tag in ("{{Word}}", "{{Root}}", "{{Definition}}")))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--url", default="http://127.0.0.1:8765", help="address of AnkiConnect (default: %(default)s)")
    parser.add_argument("--name", default="Arabic Sentence", help="name of the note type (default: %(default)s)")
    parser.add_argument("--dry-run", action="store_true", help="only print the request that would create it")
    options = parser.parse_args()

    folder = pathlib.Path(__file__).parent
    parts = ["front.html", "back.html", "css"]
    front, back, css = [(folder / f"arabic-sentence.{part}").read_text(encoding="utf-8") for part in parts]
    template = {"Name": "Sentence", "Front": front, "Back": back}
    create = request("createModel", modelName=options.name, inOrderFields=FIELDS, cardTemplates=[template], css=css)
    if options.dry_run:
        print(json.dumps(create, ensure_ascii=False, indent=2))
    elif options.name not in ask(options.url, request("modelNames")):
        ask(options.url, create)
        print(f'The note type "{options.name}" was created.')
    else:
        fields = ask(options.url, request("modelFieldNames", modelName=options.name))
        print(f'There is a note type "{options.name}" already, and nothing was changed.')
        print(f"Its fields are: {', '.join(fields)}")
        if fields not in (FIELDS, FIELDS[:7]):
            sys.exit(f"The Arabic card needs these instead: {', '.join(FIELDS)}")
        templates = ask(options.url, request("modelTemplates", modelName=options.name))
        if not any(compatible(card) for card in templates.values()):
            sys.exit("The front needs Sentence and a Word fallback when Sentence is empty. "
                     "The back needs Word, Root and Definition. Choose another name with --name.")
        if fields == FIELDS[:7]:
            print("Legacy note type. Add SentenceAudio and Thumbnail for video cards.")
        else:
            print("These are the nine fields of the Arabic card.")


if __name__ == "__main__":
    main()
