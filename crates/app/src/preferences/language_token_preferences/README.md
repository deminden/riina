# Preferred-language catalog

`iso-639.txt` projects the Library of Congress's [downloadable ISO 639-2
table](https://www.loc.gov/standards/iso639-2/ISO-639-2_utf-8.txt) to four
pipe-separated fields: bibliographic code, terminology code, two-letter code,
and English names. Semicolons delimit alternate names. The source bytes on
2026-11-30 had SHA-256
`42b71885e4dc885559fda5ad059fd81838cf4782cedb5fd08cc3431f7d067371`.

The catalog retains the `bh` identifier from the Library of Congress's [code
change record](https://www.loc.gov/standards/iso639-2/php/code_changes.php).
The reserved range `qaa-qtz` and the `cnr` entry are outside the pinned IINA
v1.5.0 suggestion set. The resulting 689 codes match that set. A dozen records
retain historical names or ordering for name-prefix compatibility: `bnt`,
`dgr`, `gre`, `nbl`, `nde`, `new`, `nno`, `nob`, `oci`, `pro`, `sai`, and `wal`.
