CREATE TABLE tool_activity (
 source_id VARCHAR(96) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
 agent_id VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
 entries LONGTEXT NOT NULL,
 updated_at DOUBLE NOT NULL,
 CONSTRAINT tool_activity_agent FOREIGN KEY (agent_id) REFERENCES agents(id),
 KEY tool_activity_recent (agent_id, updated_at)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_bin;
