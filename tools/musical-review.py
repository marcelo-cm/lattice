"""Analyze a single 16-second stereo PCM window locally, with cached weights."""
import hashlib
import json
from pathlib import Path
import sys

import numpy as np
import torch
import torchaudio

RATE = 44100
WEIGHTS = "a004b2790d73ffeaa535db458a1a79b539dfdbafbccc31f275d07e632ebd7816"


def boundary(stems):
    """Look for a sustained change in the backing, independent of the lead."""
    # 100 ms frames. Robust two-second comparisons suppress isolated snare hits.
    power = np.mean(stems.reshape(3, 160, -1) ** 2, axis=2)
    levels = 10 * np.log10(power + power.mean() * 0.001 + 1e-12)
    scores = []
    for t in range(20, 141):
        left = np.median(levels[:, t - 20:t], axis=1)
        right = np.median(levels[:, t:t + 20], axis=1)
        scores.append(np.linalg.norm(left - right))
    peak = int(np.argmax(scores))
    if scores[peak] < max(5, 1.8 * np.median(scores)):
        return None
    # A plateau cannot locate the change more precisely than its midpoint.
    start = end = peak
    while start and scores[start - 1] >= 0.95 * scores[peak]:
        start -= 1
    while end + 1 < len(scores) and scores[end + 1] >= 0.95 * scores[peak]:
        end += 1
    return round((start + end) / 20 - 6, 1)


def two_pitches(frame):
    # Require separate harmonic series. Remove the stronger voice's overtones
    # before looking for the second to avoid counting its octave twice.
    spectrum = abs(np.fft.rfft(frame * np.hanning(len(frame)), n=RATE))[:4001]
    peaks = np.flatnonzero((spectrum[1:-1] > spectrum[:-2]) &
                           (spectrum[1:-1] >= spectrum[2:])) + 1
    strongest = spectrum.max()
    peaks = peaks[(peaks >= 85) & (peaks <= 550) &
                  (spectrum[peaks] > strongest * 0.16)]
    found = []
    for pitch in peaks[np.argsort(-spectrum[peaks])]:
        if found and abs(pitch / found[0] - 1) < 0.1:
            continue
        partials = pitch * np.arange(1, 7)
        magnitudes = spectrum[partials[:, None] + np.arange(-6, 7)].max(axis=1)
        if magnitudes[0] == 0 or np.count_nonzero(magnitudes > strongest * 0.12) < 3:
            continue
        found.append(pitch)
        if len(found) == 2:
            return True
        for harmonic in range(pitch, len(spectrum), pitch):
            spectrum[harmonic - 16:harmonic + 17] = 0
    return False


def overlap(vocal, mix):
    frames = vocal.reshape(160, -1)
    floor = max(1e-10, np.mean(mix ** 2) * 0.06)
    hits = [np.mean(frame ** 2) > floor and two_pitches(frame) for frame in frames]
    counts = np.convolve(hits[40:120], np.ones(6), mode="valid")
    if counts.max() < 5:
        return None
    best = min(np.flatnonzero(counts == counts.max()), key=lambda i: abs(i - 37))
    return round((int(best) - 37) / 10, 1)


def review():
    pcm = np.frombuffer(sys.stdin.buffer.read(), dtype="<i2")
    mix = pcm.reshape(16 * RATE, 2).T.astype(np.float32) / 32768
    weights = Path(torch.hub.get_dir()) / "torchaudio/models/hdemucs_high_trained.pt"
    with weights.open("rb") as file:
        if hashlib.file_digest(file, "sha256").hexdigest() != WEIGHTS:
            raise ValueError("Unexpected HDemucs weights")
    torch.set_num_threads(4)
    model = torchaudio.models.hdemucs_high(sources=["drums", "bass", "other", "vocals"])
    model.load_state_dict(torch.load(weights, map_location="cpu", weights_only=True))
    with torch.inference_mode():
        stems = model.eval()(torch.from_numpy(mix)[None])[0].numpy().mean(axis=1)
    return dict(phrase_candidate_offset_s=boundary(stems[:3]),
                possible_vocal_overlap_offset_s=overlap(stems[3], mix))


if __name__ == "__main__":
    print(json.dumps(review()))
