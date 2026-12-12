# Transitions

[Feature index](../../README.md) · [Glossary](../../product/GLOSSARY.md)

Remember how a DJ moves between two specific recordings.

## Example

Use a recording UUID, exact title or unique search term for each endpoint. The pair must appear in this order in an imported set.

```sh
lattice transitions like "Vroom Vroom" "Everytime"
lattice transitions note "Vroom Vroom" "Everytime" "Practice the breakdown"
lattice transitions check "Vroom Vroom" "Everytime"
lattice next "Vroom Vroom" --format json
lattice transitions dislike "Vroom Vroom" "Everytime"
lattice transitions clear "Vroom Vroom" "Everytime"
```

Each direction stores one rating and one note locally. Rating keeps the note, writing a note keeps the rating, and clear removes both. A dislike leaves both tracks and the reverse direction available. Check returns personal eligibility and the [score breakdown](../graph/README.md) for eligible moves. Artist and recording exclusions always win. Raw history and exported sets stay unchanged.

## Open question

What is the least a DJ needs to save during practice to reproduce a move later?
