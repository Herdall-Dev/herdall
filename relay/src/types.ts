export interface RateLimiterBinding {
  limit(options: { key: string }): Promise<{ success: boolean }>;
}

export interface HealthCountersBinding {
  writeDataPoint(point: { blobs: string[]; doubles: number[]; indexes: string[] }): void;
}

export interface Env {
  /** Anonymous counters; a self-hosted relay runs without them. */
  HEALTH?: HealthCountersBinding;
  RELAY_ROOMS: DurableObjectNamespace;
  PUSH_AUTH_CACHE: DurableObjectNamespace;
  CLOUD_BOARDS?: DurableObjectNamespace;
  PUSH_SEND_LIMITER?: RateLimiterBinding;
  PUSH_ALERT_LIMITER?: RateLimiterBinding;
  PUSH_CAP_LIMITER?: RateLimiterBinding;
  ROOM_CONN_LIMITER?: RateLimiterBinding;
  CLOUD_BOARD_LIMITER?: RateLimiterBinding;
  CLOUD_IP_LIMITER?: RateLimiterBinding;
  CLOUD_NEW_BOARD_LIMITER?: RateLimiterBinding;

  // Vars & Secrets
  RELAY_HMAC_KEY?: string;
  APNS_TEAM_ID?: string;
  APNS_KEY_ID?: string;
  APNS_BUNDLE_ID?: string;
  APNS_PRIVATE_KEY?: string;
  FCM_PROJECT_ID?: string;
  FCM_CLIENT_EMAIL?: string;
  FCM_PRIVATE_KEY?: string;
  ALLOW_UNATTESTED_CAPABILITY?: string;
  REQUIRE_CAPABILITY_TICKET?: string;
}

export interface CachedAuthToken {
  token: string;
  expires_at_sec: number;
}
