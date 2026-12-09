<script lang="ts">
  // Decision D21: the custom ten-band equaliser. Each band is a native range input turned upright,
  // so arrow keys, Home / End and assistive tech work as for any slider; changes apply at once.
  import { t } from "../../i18n";
  import { eqBands, eqLimitDb, sound } from "../../state/sound.svelte";

  const signed = (db: number) => (db > 0 ? `+${db}` : db < 0 ? `−${-db}` : "0");
  // Fill from the 0 dB line to the thumb, in the rail's own (rotated) direction.
  const fill = (db: number) => {
    const at = (db + eqLimitDb) / (2 * eqLimitDb) * 100;
    return db >= 0 ? `transparent 50%, var(--track-fill) 50%, var(--track-fill) ${at}%, transparent ${at}%`
      : `transparent ${at}%, var(--track-fill) ${at}%, var(--track-fill) 50%, transparent 50%`;
  };
</script>

<div class="eq" role="group" aria-label={t("均衡器", "Equaliser")}>
  <div class="scale" aria-hidden="true"><span>+{eqLimitDb}</span><span>0</span><span>−{eqLimitDb}</span></div>
  {#each eqBands as band, index (band)}
    {@const db = sound.custom[index]}
    <div class="band">
      <span class="db">{signed(db)}</span>
      <div class="well">
        <input type="range" min={-eqLimitDb} max={eqLimitDb} step="0.5" value={db}
          style:--fill={fill(db)}
          aria-label={t(`${band} 赫兹`, `${band} Hz`)} aria-valuetext={`${signed(db)} dB`}
          oninput={event => sound.setBand(index, Number(event.currentTarget.value))}
          ondblclick={() => sound.setBand(index, 0)} />
      </div>
      <span class="hz">{band}</span>
    </div>
  {/each}
</div>

<style>
  .eq {
    --height: 140px;
    display: grid; grid-template-columns: 2.6em repeat(10, minmax(22px, 1fr)); gap: 0 var(--space-2);
    margin-top: var(--space-3); max-width: 560px;
  }
  .scale {
    display: flex; flex-direction: column; justify-content: space-between; align-self: center;
    height: var(--height); color: var(--ink-3); font-size: var(--text-xs); text-align: right; font-variant-numeric: tabular-nums;
  }
  .band { display: grid; justify-items: center; gap: 6px; }
  .db, .hz { color: var(--ink-3); font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
  .db { color: var(--ink-2); }
  .well { position: relative; width: 22px; height: var(--height); }
  /* A horizontal range rotated a quarter turn: up raises the band. */
  input {
    --thumb: 12px; --rail: 4px;
    position: absolute; left: 50%; top: 50%; width: var(--height); height: 22px; margin: 0;
    transform: translate(-50%, -50%) rotate(-90deg);
    appearance: none; -webkit-appearance: none; background: none; cursor: grab;
  }
  input:active { cursor: grabbing; }
  input::-webkit-slider-runnable-track {
    height: var(--rail); border-radius: var(--rail);
    background: linear-gradient(90deg, var(--fill)), var(--track);
  }
  input::-webkit-slider-thumb {
    -webkit-appearance: none; appearance: none;
    width: var(--thumb); height: var(--thumb); border-radius: 50%; border: 0;
    margin-top: calc((var(--rail) - var(--thumb)) / 2);
    background: var(--track-fill);
  }
  input:focus-visible { outline: none; }
  input:focus-visible::-webkit-slider-runnable-track { box-shadow: 0 0 0 3px var(--hover); }
  /* The 0 dB line across the rail. */
  .well::after {
    content: ""; position: absolute; left: 3px; right: 3px; top: 50%; border-top: 1px solid var(--line); pointer-events: none;
  }
</style>
