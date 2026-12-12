# What counts as the same recording?

[Proposed data model](data-model.md) · [Track identity](../features/track-identity/README.md)

A DJ needs to know whether a transition learned on one copy will work on another. Catalogs, file managers and matching tools each answer a different part of this question.

| Reference | Finding | Consequence for Lattice |
| --- | --- | --- |
| [MusicBrainz recording guidelines](https://musicbrainz.org/doc/Style/Recording) | Remixes and structurally different edits receive separate recordings. Several releases can share recorded audio. | Separate meaningful edits. A missing version label is weak evidence for the original. |
| [Discogs database glossary](https://support.discogs.com/hc/en-us/articles/360004017694-Database-Glossary) | A master groups releases and a key release represents that group. | Group for browsing. Keep transition history specific to the mix. |
| [beets matching configuration](https://beets.readthedocs.io/en/stable/reference/config.html#autotagger-matching-options) | Metadata differences contribute to a distance and thresholds control recommendations. | Expose the fields that agree or disagree. Avoid borrowing an album threshold. |
| [Picard matching controls](https://picard-docs.musicbrainz.org/en/latest/config/options_matching.html) | Picard flags close competitors. File assignment has its own threshold. | Keep competing candidates and permit abstention. A catalog match still needs a separate file binding. |
| [Mixxx library management](https://manual.mixxx.org/2.5/en/chapters/library) | A rescan can mark missing tracks and relocate files. | A missing drive must leave history usable. |
| [Spotify track relinking](https://developer.spotify.com/documentation/web-api/concepts/track-relinking) | Market availability can cause a request for one track to return another. | Never derive permanent identity from a market-specific response. See [provider constraints](../integrations/spotify/README.md). |
| [SQLite pragmas](https://www.sqlite.org/pragma.html#pragma_integrity_check) | An integrity check can miss foreign key violations. | Require both `integrity_check` and `foreign_key_check`. Neither proves track assignments are correct. |

## What the implementation teaches us

The [identity function](../../crates/core/src/track.rs) normalizes case and spaces but includes ordered credits, edit labels and provider IDs in the hash. A new guest credit can split history. Identical sparse metadata can also hide two edits. Valid JSON permits both mistakes.

The [importer](../../crates/storage/src/lib.rs) protects the first document at a given URL. Two URLs can describe one performance. A provider-specific locator can suggest a duplicate, but identical track order alone cannot establish one.

## How to challenge a rule

Use synthetic credits and licensed audio. Keep the expected decision separate from matcher inputs.

| Pair | Expected behavior |
| --- | --- |
| Same recording, changed capitalization | Retrieve the existing candidate and preserve both spellings. |
| Guest omitted by one source | Flag for review. Show paths gained, lost or shortened. |
| Same title and artist, different outro | Keep separate when the structural edit is established. |
| Two uploads of one confirmed performance | Count each adjacent entry once and retain both sources. |
| Several credited performers | Show credits without attributing each move to every DJ. |
| New provider ID | Preserve the recording UUID, rating and notes. |

Measure false merges, missed matches and abstentions separately. Compare shortest distances and reachability between unchanged endpoints before and after a proposed merge in the same graph view. The impact of a merge cannot prove that it is correct. No audio benchmark or automatic merge threshold has been established.
