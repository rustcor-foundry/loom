CREATE TABLE ssh_jump_routes (
  id              TEXT PRIMARY KEY NOT NULL,
  name            TEXT NOT NULL,
  final_server_id TEXT NOT NULL REFERENCES ssh_nodes(id) ON DELETE CASCADE,
  notes           TEXT,
  created_at      TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
  updated_at      TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE ssh_jump_route_hops (
  route_id  TEXT NOT NULL REFERENCES ssh_jump_routes(id) ON DELETE CASCADE,
  server_id TEXT NOT NULL REFERENCES ssh_nodes(id) ON DELETE CASCADE,
  hop_order INTEGER NOT NULL,
  role      TEXT NOT NULL CHECK(role IN ('bastion','intermediate','target')),
  PRIMARY KEY (route_id, hop_order)
);

CREATE INDEX idx_ssh_jump_route_hops_route ON ssh_jump_route_hops(route_id, hop_order);
CREATE INDEX idx_ssh_jump_route_hops_server ON ssh_jump_route_hops(server_id);
