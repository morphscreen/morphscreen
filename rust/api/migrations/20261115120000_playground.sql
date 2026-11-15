-- The playground's spend on our key by UTC day (playground.rs): runs and
-- dollars, so a restart doesn't start the day's budget over. No prompt,
-- answer or address is kept.
CREATE TABLE playground_days (
    day date PRIMARY KEY,
    runs integer NOT NULL DEFAULT 0,
    cost double precision NOT NULL DEFAULT 0
);
