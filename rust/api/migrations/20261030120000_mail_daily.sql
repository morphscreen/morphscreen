-- Every mail we send, counted by UTC day against the mail server it goes
-- through (mail.rs): Resend's free plan sends 100 a day and 3,000 a month,
-- its day running midnight to midnight UTC. When a day's are used, sign-in
-- by mail pauses (signup.rs) and comes back with the next day.

CREATE TABLE mail_daily (
    server      text NOT NULL,
    day         date NOT NULL,
    sent        integer NOT NULL DEFAULT 0 CHECK (sent >= 0),
    -- The server said the day's or the month's mail was used before our count did.
    used_up     boolean NOT NULL DEFAULT false,
    PRIMARY KEY (server, day)
);
