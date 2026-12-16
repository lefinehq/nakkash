### D189. A marker reads no more cue-point parameters than its list holds

**Status:** accepted, 2026-12-16.

**Context.** A marker is a `LIST:Nmrd`: an `NmHd` header, five `Utf8` text fields, then a key and a value per cue-point parameter, each a `Utf8`. The header's `parameters` field says how many pairs follow. The decoder read that many pairs with a collect over `0..parameters`, which reserves room for all of them before reading any. A damaged header that claims 0xd900_0000 pairs asked for 174 GB up front and the import aborted on the allocation: the import fuzzer's `oom` finding (repro `colab/fuzz/repros/import/9d78691d650d.json`, one changed word in a marker header of a corpus file). Pairs past the list's last `Utf8` were filled with empty strings, so even a count that fitted in memory made that many empty parameters.

**Decision.** The header's count is an upper bound. Pairs are read while the list still holds a `Utf8` for the key; a key with no value after it keeps an empty value, as before. Nothing is reserved from the count.

**Why.** A parameter is something the list stores, so the list's own chunks are the evidence of how many there are; the count cannot add pairs that are not there. A well-formed marker's count matches its chunks, so its parameters are unchanged.

**What is verified and what is derived.** Verified by a test: a marker whose header claims 0xd900_0000 parameters with one pair in its list reads that one pair (`nakkash-import` `a_marker_reads_no_more_parameters_than_its_list_holds`); the existing marker tests are unchanged. Measured on the fuzzer's repro: the import went from an abort on a 174 GB allocation to a finished import in under a second.

**Consequences.** A damaged marker header no longer stops an import or fills a marker with empty parameters. The fuzzer's `hang: import ran past 20s` finding (`227e693a733a`) is not covered: its mutated file imports in the same time as its unchanged base (about 3.5 s on the Mac, spent baking expressions), so it is the 20 s limit under load, not a loop.
