# Lattice · Remember what works between tracks

[Vision](VISION.md) · [Glossary](GLOSSARY.md) · [Roadmap](ROADMAP.md)

I want to give my agent a DJ set and ask what I can learn from it. When I play a track, I want to know where I’ve taken it before, where other DJs took it, and which moves I want to try next.

## Start with a link

“Here’s a video. Extract the DJ set and add it to my graph.”

The agent should be able to do the whole job without opening an app window or asking me to copy a tracklist. It should tell me what it found, what it added, and where it needs help. I want to be able to correct one track later without importing the set again.

Imagine the video lists *Von dutch* at 12:40 and *Rush* at 15:10. The listing gives me a lead. It does not tell me which remix played, when the bass changed, or whether the DJ layered the two tracks. I want to jump back to that moment and hear it for myself.

If there’s an unidentified track in between, keep its place. Otherwise the next time I ask who went straight from *Von dutch* to *Rush*, I’ll get a false answer.

## What gets lost

A set list preserves one route through the music. The next time I play the same track, the room might need a different turn. My best options might be scattered across five past sets and a practice session I never recorded.

Even if I find the right pair, I can still forget the detail that made it work. Which remix did I use? Did I let the vocal finish? Did I bring the drums in early? Was that a transition I loved or one I spent the next minute trying to get out of?

## One moment in a set

Imagine I’m playing the A. G. Cook remix of *Von dutch*. I planned to go into *Rush*. The room has other ideas.

| What I remember | What I need to know now |
| --- | --- |
| I practiced going into *Rush*. | “Bring the drums in under the last vocal. Wait eight bars before swapping the bass.” |
| I went into *Vroom Vroom* at two parties. | Which sets were those? Did I ever mark that move as a keeper? |
| *Talk talk* might work. | Have I tried it, or is this a new idea? |

These are illustrative examples. The distinction matters even when all three tracks look equally promising on paper.

## What Lattice has to get right

- **Keep my judgment separate from my history.** Playing two tracks in sequence tells me what happened. Only I can say whether I want to repeat it.
- **Show where each answer came from.** I can tell whether a claim comes from my Serato history, another DJ’s published tracklist, audio recognition, or my own notes. A move I discover in ten other sets still counts as zero plays by me.
- **Make the same work available to me and my agent.** Either of us can import, inspect, correct and query a set from the terminal. Repeating an import leaves the counts unchanged.
- **Remember the exact move.** A note belongs to a direction and a version of each track. Going back the other way can take a different technique.
- **Let me change my mind.** During prep, I want to follow a few possible routes. During a set, I want to see my next options at a glance. Taking a detour should leave the original plan intact.
- **Earn my trust on the Mac I perform with.** I need my saved moves offline. If I close Lattice mid-set, Serato should keep playing and my library should stay untouched.

## Done when

1. I give my agent a link to a recorded set. It adds the ordered tracks it can identify and reports gaps. If it cannot access enough evidence, it explains what is missing and leaves the graph unchanged.
2. I ask “What have other DJs played after this track that I haven’t tried?” I can trace an answer back to the original set and timestamp when available.
3. I practice one of those moves and save the detail that made it work. Next time I ask, I get my note alongside the original reference. I can still tell which part came from whom.
