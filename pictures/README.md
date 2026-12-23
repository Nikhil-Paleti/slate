# Pictures

Every pull request that changes the web app gets pictures of the main
screens, with made-up data, in light, dark and phone size.

- **See them:** the Pictures check, then its Summary.
- **Add a screen:** one line in [`screens.mjs`](screens.mjs).
- **Change the data:** [`seed.mjs`](seed.mjs).
- **Download them** (agents):
  ```sh
  gh api "repos/Nikhil-Paleti/slate/actions/runs/$RUN/artifacts" --jq '.artifacts[] | [.id, .name] | @tsv'
  gh api "repos/Nikhil-Paleti/slate/actions/artifacts/$ID/zip" > pictures.zip
  ```
