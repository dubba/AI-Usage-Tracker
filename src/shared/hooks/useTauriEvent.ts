import { useEffect, useRef } from "react";
import { subscribeTauriEvent } from "../lib/tauri-event";

/** Subscribes to a Tauri event for the lifetime of the component (see `subscribeTauriEvent`). */
export function useTauriEvent<T>(event: string, handler: (payload: T) => void, enabled = true): void {
  const handlerRef = useRef(handler);
  useEffect(() => {
    handlerRef.current = handler;
  });

  useEffect(() => {
    if (!enabled) return;
    return subscribeTauriEvent<T>(event, (payload) => handlerRef.current(payload));
  }, [event, enabled]);
}
