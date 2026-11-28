-- Favourites are gone from the website and the API (ADR 0022, update 2026-11-28): drop their
-- table and the saved rows with it. The owner chose to drop them. IF EXISTS, so running this
-- twice changes nothing.
DROP TABLE IF EXISTS favourite_emotes;
