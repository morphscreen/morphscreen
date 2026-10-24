-- The model included on paid plans (roadmap P8): whose key paid for a call,
-- and what it cost us when the key was ours; a day's calls on our key, which
-- the free tier's 100 a month are counted against.

ALTER TABLE calls ADD COLUMN ours boolean NOT NULL DEFAULT false;
-- Dollars, as OpenRouter reported them: the answer and any repair together.
ALTER TABLE calls ADD COLUMN cost double precision;
ALTER TABLE usage_daily ADD COLUMN included integer NOT NULL DEFAULT 0;
