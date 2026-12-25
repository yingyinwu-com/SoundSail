<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  getLyricState,
  getSettings,
  saveSettings,
  setLyricLocked,
  toggleLyricWindow,
} from './utils/api';
import type { LyricPayload, LyricStylePayload } from './types';

const PALETTE = [
  { color: '#f8fafc', label: '经典亮白' },
  { color: '#7dd3fc', label: '帆青' },
  { color: '#fde68a', label: '暖金' },
];

const currentLine = ref('SoundSail 桌面歌词');
const nextLine = ref('播放歌曲后自动同步当前句与下一句');
const locked = ref(false);
const fontSize = ref(25);
const textColor = ref('#f8fafc');

const unlisteners: UnlistenFn[] = [];

async function persistStyle(nextSize: number, nextColor: string) {
  fontSize.value = Math.max(18, Math.min(40, nextSize));
  textColor.value = nextColor;
  try {
    const s = await getSettings();
    await saveSettings({
      ...s,
      lyricFontSize: fontSize.value,
      lyricColor: textColor.value,
    });
  } catch {
    // ignore
  }
}

async function handleMouseDown(e: MouseEvent) {
  if (locked.value || e.button !== 0) return;
  const target = e.target as HTMLElement | null;
  if (target?.closest('.lyric-toolbar')) return;
  try {
    await getCurrentWindow().startDragging();
  } catch {
    // ignore drag failures
  }
}

async function handleLock() {
  try {
    locked.value = await setLyricLocked(true);
  } catch {
    // ignore
  }
}

async function handleHide() {
  try {
    await toggleLyricWindow();
  } catch {
    // ignore
  }
}

onMounted(async () => {
  try {
    const [state, settings] = await Promise.all([getLyricState(), getSettings()]);
    locked.value = state.locked;
    fontSize.value = settings.lyricFontSize || 25;
    textColor.value = settings.lyricColor || '#f8fafc';
  } catch {
    // ignore
  }

  unlisteners.push(
    await listen<LyricPayload>('lyric-update', (event) => {
      const payload = event.payload;
      currentLine.value = payload.current || payload.title || ' ';
      nextLine.value = payload.next || '';
    }),
  );

  unlisteners.push(
    await listen<boolean>('lyric-lock-changed', (event) => {
      locked.value = Boolean(event.payload);
    }),
  );

  unlisteners.push(
    await listen<LyricStylePayload>('lyric-style-changed', (event) => {
      if (event.payload.fontSize) {
        fontSize.value = Math.max(18, Math.min(40, event.payload.fontSize));
      }
      if (event.payload.color) {
        textColor.value = event.payload.color;
      }
    }),
  );
});

onUnmounted(() => {
  for (const fn of unlisteners) fn();
});
</script>

<template>
  <div
    class="lyric-shell"
    :class="{ interactive: !locked }"
    :style="{
      '--lyric-size': `${fontSize}px`,
      '--lyric-color': textColor,
    }"
    @mousedown="handleMouseDown"
  >
    <span v-if="!locked" class="lyric-drag-tip">拖动调整位置</span>

    <div v-if="!locked" class="lyric-toolbar">
      <div class="color-dots" title="歌词颜色">
        <button
          v-for="item in PALETTE"
          :key="item.color"
          type="button"
          class="color-dot"
          :class="{ active: textColor === item.color }"
          :style="{ background: item.color }"
          :title="item.label"
          @click="persistStyle(fontSize, item.color)"
        />
      </div>
      <button
        class="lyric-tool-btn"
        type="button"
        title="缩小字号"
        @click="persistStyle(fontSize - 2, textColor)"
      >
        A-
      </button>
      <button
        class="lyric-tool-btn"
        type="button"
        title="放大字号"
        @click="persistStyle(fontSize + 2, textColor)"
      >
        A+
      </button>
      <button class="lyric-tool-btn" type="button" title="锁定并鼠标穿透" @click="handleLock">
        锁定穿透
      </button>
      <button class="lyric-tool-btn" type="button" title="隐藏歌词" @click="handleHide">
        隐藏
      </button>
    </div>

    <div class="lyric-lines">
      <div class="lyric-current">{{ currentLine }}</div>
      <div v-if="nextLine" class="lyric-next">{{ nextLine }}</div>
    </div>
  </div>
</template>
