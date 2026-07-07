CREATE TABLE mission_control_snapshots (
  id            TEXT PRIMARY KEY NOT NULL,
  snapshot_json TEXT NOT NULL,
  updated_at    TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);
