import { onUnmounted, ref } from "vue";
import { transcribeWithWhistle } from "../assistant/whistle";
import { isLinux } from "../utils/platform";
import { requestNativeMicAccess } from "./useMicPermission";

export interface DictationNotify {
  toast?: (msg: string) => void;
  warn?: (msg: string) => void;
}

/**
 * Dictation for text inputs, backed by Whistle (on-device speech-to-text —
 * only active when the Labs → Whistle setting is enabled). Records from the
 * mic with MediaRecorder, decodes to 16 kHz mono PCM and hands it to Whistle;
 * the transcript is reported through `onResult` (the caller inserts it into
 * its input). Toast/warning messages go through the host app's `notify`.
 */
export function useDictation(onResult: (text: string) => void, notify: DictationNotify = {}) {
  const recording = ref(false);
  const busy = ref(false);

  let mediaStream: MediaStream | null = null;
  let recorder: MediaRecorder | null = null;
  let chunks: Blob[] = [];

  async function decodeToPcm16k(blob: Blob): Promise<Float32Array> {
    const buf = await blob.arrayBuffer();
    const ctx = new OfflineAudioContext(1, 1, 16000);
    const audio = await ctx.decodeAudioData(buf);
    // Resample to 16 kHz mono by rendering through an OfflineAudioContext.
    const render = new OfflineAudioContext(1, Math.ceil(audio.duration * 16000), 16000);
    const src = render.createBufferSource();
    src.buffer = audio;
    src.connect(render.destination);
    src.start();
    const rendered = await render.startRendering();
    return rendered.getChannelData(0);
  }

  async function start(): Promise<void> {
    if (recording.value || busy.value) return;
    // Linux desktop: dictation is not available (mic access is denied at the
    // webview level), so refuse instead of touching getUserMedia.
    if (isLinux()) {
      notify.warn?.("Dictation is not available on Linux.");
      return;
    }
    // On macOS desktop this shows the real system mic prompt (AVFoundation);
    // getUserMedia alone does not reliably trigger it inside WKWebView.
    if (!(await requestNativeMicAccess())) {
      notify.warn?.("Microphone access was denied — dictation needs mic permission.");
      return;
    }
    try {
      mediaStream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch {
      notify.warn?.("Microphone access was denied — dictation needs mic permission.");
      return;
    }
    chunks = [];
    recorder = new MediaRecorder(mediaStream);
    recorder.ondataavailable = (e) => {
      if (e.data.size > 0) chunks.push(e.data);
    };
    recorder.onstop = () => {
      void (async () => {
        busy.value = true;
        try {
          const pcm = await decodeToPcm16k(new Blob(chunks));
          const text = (await transcribeWithWhistle(pcm)).trim();
          if (text) onResult(text);
        } catch (err) {
          notify.warn?.(`Dictation failed: ${err instanceof Error ? err.message : String(err)}`);
        } finally {
          busy.value = false;
          mediaStream?.getTracks().forEach((t) => t.stop());
          mediaStream = null;
          recorder = null;
        }
      })();
    };
    recorder.start();
    recording.value = true;
    notify.toast?.("Listening… tap the microphone again to stop.");
  }

  function stop(): void {
    if (!recording.value) return;
    recording.value = false;
    recorder?.stop();
  }

  async function toggle(): Promise<void> {
    if (recording.value) stop();
    else await start();
  }

  onUnmounted(() => {
    if (recording.value) stop();
    mediaStream?.getTracks().forEach((t) => t.stop());
  });

  return { recording, busy, toggle };
}
