# Dictionary sources

The compiled dictionaries in this directory (`ru.fst`, `en.fst`) are fst maps
of `word → frequency rank` (rank 0 = most frequent). They are embedded into
the RustSwitcher binary. The text sources are not committed; regenerate them
with `tools/build-dictionaries.ps1`.

## Russian

1. **Frequency-ranked lemmas** — [Digital Pushkin Lab, "Russian Word
   Frequency Lists for Children"](https://github.com/Digital-Pushkin-Lab/Russian-Word-Frequency-Lists-for-Children),
   `wordlist_detcorpus_50000.csv`, licensed **CC0-1.0**. The list is derived
   from [DetCorpus](http://detcorpus.ru/), a corpus of Russian literature for
   children. Modifications: lemmas were lowercased, filtered to Cyrillic
   words of 1–24 characters, and mapped from `ipm` order to consecutive ranks.
2. **Word forms** — [danakt/russian-words](https://github.com/danakt/russian-words),
   `russian.txt`, licensed **MIT**, Copyright (c) 2020 Danakt Frost.
   Modifications: converted from Windows-1251 to UTF-8, lowercased, filtered to
   Cyrillic words of 1–24 characters, and merged with a flat rank below every
   ranked lemma.

The MIT notice for the word-form list:

```
MIT License

Copyright (c) 2020 Danakt Frost

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## English

- **Frequency-ranked words** — [bitrice/english-words-by-frequency](https://github.com/bitrice/english-words-by-frequency),
  `wiktionary_words.zip`, dedicated to the public domain under the
  **Unlicense**. Modifications: ASCII words of 1–24 characters only, the
  50,000 most frequent kept, consecutive ranks assigned.

## License of the compiled data

The compiled fst files are derived from the sources above and keep their
respective terms: the Russian frequency ranks are CC0, the Russian word forms
are MIT (notice above), and the English list is public domain. None of this
affects the license of the RustSwitcher source code itself
(MIT OR Apache-2.0).
