# Integrity and package files (`.MD5`, `.sbn`, `.pi`)

Status: stub, by choice

| Extension | What is known                                                                                                                                                                                                                         |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `.MD5`    | 16 bytes beside a scenario, database or `.sbn` file. It is **not** the plain MD5 of that file (0 of 17 matched), so the game must mix in something else. One is 17 bytes, through the same newline damage as in [proxy.md](proxy.md). |
| `.sbn`    | Looks : no header, no repeated start. Found as `_.sbn` in asset folders and under `PreLoad/`.                                                                                                                                         |
| `.pi`     | Text, one item per line: a number, the provider, a protection word (`eProtected`), then file paths of the package.                                                                                                                    |

These appear to protect official content and scoring. This project does not try to
reproduce or defeat them. A reimplementation should:

1. Ignore `.MD5` and `.sbn`, and load the plain data beside them.
2. Never present its own scores as verified by the original game.

## Open questions

- Does the original refuse a scenario when its `.MD5` is missing or wrong?
