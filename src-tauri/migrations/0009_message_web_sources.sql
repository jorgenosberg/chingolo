-- Pages a general-chat reply found with web search: a JSON list of {title, url}.
ALTER TABLE messages ADD COLUMN web_sources TEXT;
