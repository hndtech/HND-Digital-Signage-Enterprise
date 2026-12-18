import { StreamServiceClient } from '@/lib/api/distribution/v1/stream/stream_grpc_pb';
import { StreamClientMessage, HeartbeatPing } from '@/lib/api/distribution/v1/stream/stream.common_pb';
import { getGrpcClient } from '@/lib/core/grpcClient';

type DeviceListener = (data: any) => void;

class DeviceStreamHub {
  private listeners: Map<string, Set<DeviceListener>> = new Map();

  subscribe(deviceId: string, listener: DeviceListener): () => void {
    if (!this.listeners.has(deviceId)) {
      this.listeners.set(deviceId, new Set());
    }
    this.listeners.get(deviceId)!.add(listener);

    return () => {
      const set = this.listeners.get(deviceId);
      if (set) {
        set.delete(listener);
        if (set.size === 0) {
          this.listeners.delete(deviceId);
        }
      }
    };
  }

  broadcast(deviceId: string, data: any) {
    if (deviceId === 'all') {
      this.listeners.forEach((set) => {
        set.forEach((listener) => {
          try {
            listener(data);
          } catch (_) {}
        });
      });
      return;
    }

    const set = this.listeners.get(deviceId);
    if (set) {
      set.forEach((listener) => {
        try {
          listener(data);
        } catch (_) {}
      });
    }
  }

  hasSubscribers(deviceId: string): boolean {
    const set = this.listeners.get(deviceId);
    return !!set && set.size > 0;
  }
}

const globalForHub = global as unknown as {
  deviceStreamHub?: DeviceStreamHub;
  deviceStreamBridgeStarted?: boolean;
};

export const deviceStreamHub = globalForHub.deviceStreamHub || new DeviceStreamHub();
if (process.env.NODE_ENV !== 'production') {
  globalForHub.deviceStreamHub = deviceStreamHub;
}

function startGlobalBackendStreamBridge() {
  if (globalForHub.deviceStreamBridgeStarted || typeof window !== 'undefined') return;
  globalForHub.deviceStreamBridgeStarted = true;

  let reconnectAttempt = 0;
  let reconnectTimer: ReturnType<typeof setTimeout> | null = null;

  const scheduleReconnect = () => {
    if (reconnectTimer) return;
    const delayMs = Math.min(30_000, 2_000 * Math.pow(2, reconnectAttempt));
    reconnectAttempt = Math.min(reconnectAttempt + 1, 5);
    reconnectTimer = setTimeout(() => {
      reconnectTimer = null;
      connect();
    }, delayMs);
  };

  const connect = () => {
    try {
      const client = getGrpcClient(StreamServiceClient);
      const call = client.displayStream();

      const sendPing = () => {
        try {
          const msg = new StreamClientMessage();
          msg.setDeviceId('web-sse-bridge');
          msg.setTimestamp(Date.now());
          const ping = new HeartbeatPing();
          ping.setMemoryPercent(0);
          ping.setStorageFreeBytes(0);
          msg.setPing(ping);
          call.write(msg);
        } catch (_) {}
      };

      sendPing();
      const pingTimer = setInterval(sendPing, 15000);

      call.on('data', (serverMsg: any) => {
        reconnectAttempt = 0;
        try {
          const obj = serverMsg.toObject ? serverMsg.toObject() : serverMsg;
          const rawJson = obj.payloadJson || obj.payload_json;
          if (rawJson && typeof rawJson === 'string' && rawJson.trim().startsWith('{')) {
            const parsed = JSON.parse(rawJson);
            deviceStreamHub.broadcast('all', parsed);
          }
        } catch (_) {}
      });

      let cleaned = false;
      const cleanupAndReconnect = () => {
        if (cleaned) return;
        cleaned = true;
        clearInterval(pingTimer);
        scheduleReconnect();
      };

      call.on('error', cleanupAndReconnect);
      call.on('end', cleanupAndReconnect);
    } catch (_) {
      scheduleReconnect();
    }
  };

  connect();
}

startGlobalBackendStreamBridge();
