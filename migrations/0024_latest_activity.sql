-- To show the latest of all projects without sorting everything that ever happened.
CREATE INDEX activity_latest ON activity (quiet, at, id);
