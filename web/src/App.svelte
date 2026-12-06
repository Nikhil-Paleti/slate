<script lang="ts">
  // The app shell. Data, sync and screens come in the next PRs.
</script>

<div class="window glass">
  <main>
    <h1>slate</h1>
    <p>Loading your issues…</p>
  </main>
</div>

<style>
  .window {
    position: fixed;
    inset: var(--window-inset);
    border-radius: var(--radius-window);
    overflow: hidden;
    display: grid;
    place-items: center;
  }

  h1 {
    margin: 0;
    font-size: var(--text-title);
    letter-spacing: -0.01em;
  }

  p {
    color: var(--sub);
  }
</style>
