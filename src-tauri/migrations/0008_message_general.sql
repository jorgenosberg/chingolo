-- A reply written in general chat (no sources, chosen by the user). Shown with a label.
ALTER TABLE messages ADD COLUMN general INTEGER NOT NULL DEFAULT 0;
