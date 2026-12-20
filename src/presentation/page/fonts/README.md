# Bundled fonts

Compiled into the `csview` binary and served over `csview://`, so the interface looks the
same on a machine that has neither font installed (FR-59). Latin and Latin Extended
subsets only, variable weight. The files are the same as in `mark`.

| Font           | Used for                   | Upstream                                     | Licence                                            |
| -------------- | -------------------------- | -------------------------------------------- | -------------------------------------------------- |
| Inter          | The interface and the grid | <https://github.com/rsms/inter>              | SIL Open Font Licence 1.1, `Inter-OFL.txt`         |
| JetBrains Mono | The edit bar               | <https://github.com/JetBrains/JetBrainsMono> | SIL Open Font Licence 1.1, `JetBrainsMono-OFL.txt` |

`../style.css` declares the `@font-face` rules with relative URLs, which resolve against
the stylesheet's own address.
