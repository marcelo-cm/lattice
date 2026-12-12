# Allowed dependencies

Generated from `tools/policy.toml` by `just glossary`.

Arrows point to allowed dependencies. Crate roots wire the modules together.
Capitalized storage names and app_dir are root items.

## Workspace

```mermaid
flowchart LR
    m_lattice[lattice]
    m_lattice --> m_lattice-core[lattice-core]
    m_lattice --> m_lattice-storage[lattice-storage]
    m_lattice-core[lattice-core]
    m_lattice-storage[lattice-storage]
    m_lattice-storage --> m_lattice-core[lattice-core]
```

## Core

```mermaid
flowchart LR
    m_doctor[doctor]
    m_doctor --> m_graph[graph]
    m_doctor --> m_set[set]
    m_doctor --> m_track[track]
    m_graph[graph]
    m_graph --> m_set[set]
    m_graph --> m_taste[taste]
    m_graph --> m_track[track]
    m_session[session]
    m_session --> m_track[track]
    m_set[set]
    m_set --> m_track[track]
    m_taste[taste]
    m_taste --> m_track[track]
    m_track[track]
```

## Storage

```mermaid
flowchart LR
    m_doctor[doctor]
    m_doctor --> m_Library[Library]
    m_doctor --> m_entries[entries]
    m_doctor --> m_identity[identity]
    m_doctor --> m_practice[practice]
    m_doctor --> m_session[session]
    m_entries[entries]
    m_entries --> m_Library[Library]
    m_entries --> m_practice[practice]
    m_entries --> m_recordings[recordings]
    m_history[history]
    m_history --> m_Import[Import]
    m_history --> m_Library[Library]
    m_history --> m_recordings[recordings]
    m_history --> m_serato[serato]
    m_identity[identity]
    m_identity --> m_Library[Library]
    m_identity --> m_practice[practice]
    m_practice[practice]
    m_practice --> m_Library[Library]
    m_practice --> m_recordings[recordings]
    m_recordings[recordings]
    m_serato[serato]
    m_serato --> m_Library[Library]
    m_session[session]
    m_session --> m_Import[Import]
    m_session --> m_Library[Library]
    m_taste[taste]
    m_taste --> m_Library[Library]
```

## CLI

```mermaid
flowchart LR
    m_config[config]
    m_config --> m_app_dir[app_dir]
    m_doctor[doctor]
    m_entries[entries]
    m_graph[graph]
    m_graph --> m_config[config]
    m_graph --> m_track[track]
    m_identity[identity]
    m_next[next]
    m_next --> m_config[config]
    m_next --> m_track[track]
    m_serato[serato]
    m_session[session]
    m_session --> m_config[config]
    m_session --> m_serato[serato]
    m_session --> m_track[track]
    m_taste[taste]
    m_taste --> m_track[track]
    m_track[track]
```
