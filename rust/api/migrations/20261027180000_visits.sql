-- Visits to the website, counted without cookies (roadmap N6, visits.rs):
-- totals a day by page, source and country. pages counts each visitor's
-- pages once a day; visitors counts a visitor on the first page they saw
-- that day, so its sum over a day is the day's visitors.
CREATE TABLE visits (
    day       date NOT NULL,
    path      text NOT NULL,
    source    text NOT NULL,
    country   text NOT NULL,
    pages     integer NOT NULL DEFAULT 0,
    visitors  integer NOT NULL DEFAULT 0,
    PRIMARY KEY (day, path, source, country)
);
