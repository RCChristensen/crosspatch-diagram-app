# Languages and spellings

Every message in the program is written in US English. A language or spelling is one text file in this folder, built into the program (nothing is read from
disk or the network when it runs). The choice is made from the status bar (bottom right) and saved with the other settings (`Privacy::language`).

| File | What it is |
|---|---|
| `en-US.txt` | The default. Nothing to translate; the file only explains itself. |
| `en-GB.txt` | A spelling file: `US word = UK word`, whole words only, capitalization kept. |
| `sv-SE.txt`, `da-DK.txt`, `es-ES.txt`, `fr-FR.txt`, `de-DE.txt`, `it-IT.txt`, `pt-BR.txt` | Language files: the first line after the comments is `@whole`, then one `English message = translation` per line. |

All the language files were written by Claude, not by a native speaker; each should be read by one. A wrong line is fixed by editing that line, nothing else.

## File format

- A line is `English message = translation`. When the message or the translation itself contains an `=`, put a **tab** between them instead.
- `#` starts a comment line; `@whole` (language files only) says that messages are replaced only when the whole message matches.
- A message the file does not list stays in English, so a language can be filled in a little at a time.
- `{}` stands for a number or name the program fills in; keep the same number of `{}` in the translation.
- Spaces around a message (an indent) are kept by the program; leave them out of the file. A message with a trailing `...`, `:` or arrow is found without it.
- Messages that need a line break cannot be listed (the line is the unit); they are left in English or split into separate messages in the code.

## Adding a language

1. Copy `sv-SE.txt` to a new file (for example `nl-NL.txt`) and translate every answer.
2. In `mod.rs` add a variant to `Locale`, a line in `Locale::ALL`, and its code, name (in its own language) and `include_str!` line.
3. Run `./check.sh`. The tests check that the new file lists exactly the same messages as the others, keeps the `{}` marks, has no blank or damaged lines, and
   is not just English copied over.
4. Run the language hunts by hand once (`cargo test languages -- --ignored --test-threads=1 --nocapture`, and `every_language_fits_the_ribbon_and_the_windows`):
   they switch the program through every language and check that nothing is left in English where a translation exists, that nothing mixes when switching, that the
   ribbon and every window still fit, and that no ribbon word is broken across two rows. Long words may need a shorter ribbon label in that language.

## Putting a new message through the language layer

Text goes through `locale::t("...")` (or `locale::tf("... {} ...", &[&a, &b])` when it has numbers or names in it) on its way to the screen. Most buttons, labels,
menus, titles and hints already do. A new message needs a line in every language file; the test `every_message_sent_through_the_language_layer_has_a_translation`
fails until it has one, and `no_language_file_keeps_a_translation_for_text_the_program_no_longer_contains` finds a line left behind after a text is reworded.
Text that is the same in every language on purpose (an example address, a symbol) is listed in `src/tests/locale_files.rs`.
