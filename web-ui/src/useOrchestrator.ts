import { useEffect, useRef, useState, useCallback } from "react";
import type { StateSnapshot, WsEvent } from "./types";

// Dev: connect directly to Rust backend :7700 (proxy can't handle WS upgrade + HMR together)
// Prod: same host as the page (axum serves static + WS)
const WS_URL = process.env.NODE_ENV === "development"
  ? "ws://localhost:7700/ws"
  : `ws://${window.location.host}/ws`;

const EMPTY: StateSnapshot = {
  agents: [], pending: [], running: [], done: [],
  mcp_servers: [], skills_count: 0, log_tail: [], total_cost_usd: 0,
};

export function useOrchestrator() {
  const [state, setState] = useState<StateSnapshot>(EMPTY);
  const [connected, setConnected] = useState(false);
  const [retryCount, setRetryCount] = useState(0);
  const [outputMap, setOutputMap] = useState<Record<string, string>>({});
  const wsRef = useRef<WebSocket | null>(null);
  const reconnectTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const stateRef = useRef(setState);
  stateRef.current = setState;

  const handleMessage = useCallback((e: MessageEvent) => {
    try {
      const event: WsEvent = JSON.parse(e.data as string);

      if (event.type === "state_sync") {
        stateRef.current({
          agents: event.agents,
          pending: event.pending,
          running: event.running,
          done: event.done,
          mcp_servers: event.mcp_servers,
          skills_count: event.skills_count,
          log_tail: event.log_tail,
          total_cost_usd: event.total_cost_usd,
        });
        return;
      }

      if (event.type === "log_line") {
        stateRef.current(s => ({
          ...s,
          log_tail: [...s.log_tail.slice(-299), event.line],
        }));
        return;
      }

      if (event.type === "output_chunk") {
        setOutputMap(m => ({
          ...m,
          [event.task_id]: (m[event.task_id] ?? "") + event.text,
        }));
      }
    } catch {
      // ignore malformed messages
    }
  }, []);

  const connect = useCallback(() => {
    // Close any existing connection
    if (wsRef.current && wsRef.current.readyState < WebSocket.CLOSING) {
      wsRef.current.onclose = null; // prevent reconnect loop
      wsRef.current.close();
    }

    const ws = new WebSocket(WS_URL);
    wsRef.current = ws;

    ws.onopen = () => {
      setConnected(true);
      setRetryCount(0);
    };

    ws.onclose = () => {
      setConnected(false);
      setRetryCount(n => n + 1);
      // Exponential backoff: 1s, 2s, 4s, max 8s
      const delay = Math.min(1000 * 2 ** Math.min(retryCount, 3), 8000);
      reconnectTimer.current = setTimeout(connect, delay);
    };

    ws.onerror = () => {
      // onclose will fire after onerror, handles reconnect
    };

    ws.onmessage = handleMessage;
  }, [handleMessage, retryCount]);

  useEffect(() => {
    connect();
    return () => {
      if (reconnectTimer.current) clearTimeout(reconnectTimer.current);
      if (wsRef.current) {
        wsRef.current.onclose = null;
        wsRef.current.close();
      }
    };
  // Only run once on mount
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const createTask = useCallback(async (
    agent: string,
    title: string,
    description: string,
    priority = "normal",
  ) => {
    try {
      const res = await fetch("/api/task", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ agent, title, description, priority }),
      });
      return res.ok ? (await res.json() as { task_id: string }) : null;
    } catch {
      return null;
    }
  }, []);

  return { state, connected, retryCount, outputMap, createTask };
}
