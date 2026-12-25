PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE space (
        id text primary key,
        name text not null,
        parent text references space (id),
        herdr text unique
    ) strict;
INSERT INTO space VALUES('fcs','tidewater',NULL,NULL);
INSERT INTO space VALUES('nqh','auth','fcs',NULL);
CREATE TABLE task (
        id text primary key,
        space text references space (id),
        parent text references task (id) deferrable initially deferred,
        pos integer not null,
        title text not null,
        body text,
        status text not null,
        assignee text,
        importance text not null,
        created integer not null,
        created_by text not null,
        changed integer not null,
        finished integer,
        finished_by text, plan text,
        check ((space is null) <> (parent is null))
    ) strict;
INSERT INTO task VALUES('xdv','nqh',NULL,0,'Rotate tokens on refresh',NULL,'doing',NULL,'normal',1797770199202,'you',1797770199261,NULL,NULL,'S1.2');
INSERT INTO task VALUES('hrk',NULL,'xdv',0,'Keep the old one valid','Some *text*.','done',NULL,'normal',1797770199243,'you',1797770199271,1797770199271,'auth/builder',NULL);
CREATE TABLE change (
        n integer primary key autoincrement,
        at integer not null,
        by text not null,
        label text not null,
        diff text not null,
        state text not null default 'on',
        hits text,
        hits_on integer
    ) strict;
INSERT INTO change VALUES(1,1797770199202,'you','Add “Rotate tokens on refresh” from the plan','{"added":[{"task":{"id":"xdv","title":"Rotate tokens on refresh","body":null,"status":"todo","assignee":null,"importance":"normal","created":1797770199202,"created_by":"you","changed":1797770199202,"finished":null,"finished_by":null,"plan":"S1.2"},"at":{"slot":{"space":"nqh"},"space":"nqh","prev":null,"next":null,"index":0,"order":0}}],"removed":[],"moved":[],"edited":[]}','on',NULL,NULL);
INSERT INTO change VALUES(2,1797770199243,'you','Add “Keep the old one valid”','{"added":[{"task":{"id":"hrk","title":"Keep the old one valid","body":null,"status":"todo","assignee":null,"importance":"normal","created":1797770199243,"created_by":"you","changed":1797770199243,"finished":null,"finished_by":null,"plan":null},"at":{"slot":{"task":"xdv"},"space":"nqh","prev":null,"next":null,"index":0,"order":1}}],"removed":[],"moved":[],"edited":[]}','on',NULL,NULL);
INSERT INTO change VALUES(3,1797770199261,'you','Start “Rotate tokens on refresh”','{"added":[],"removed":[],"moved":[],"edited":[{"id":"xdv","fields":{"changed":[1797770199202,1797770199261],"status":["todo","doing"]}}]}','on',NULL,NULL);
INSERT INTO change VALUES(4,1797770199267,'you','Edit the text of “Keep the old one valid”','{"added":[],"removed":[],"moved":[],"edited":[{"id":"hrk","fields":{"body":[null,"Some *text*."],"changed":[1797770199243,1797770199267]}}]}','on',NULL,NULL);
INSERT INTO change VALUES(5,1797770199271,'auth/builder','Finish “Keep the old one valid”','{"added":[],"removed":[],"moved":[],"edited":[{"id":"hrk","fields":{"changed":[1797770199267,1797770199271],"finished":[null,1797770199271],"finished_by":[null,"auth/builder"],"status":["todo","done"]}}]}','on',NULL,NULL);
INSERT INTO change VALUES(6,1797770199275,'you','Edit “Rotate tokens on refresh”','{"added":[],"removed":[],"moved":[],"edited":[{"id":"xdv","fields":{"changed":[1797770199261,1797770199275],"title":["Rotate tokens on refresh","Rotate the tokens"]}}]}','undone',NULL,NULL);
CREATE TABLE counter (next integer not null) strict;
INSERT INTO counter VALUES(4);
PRAGMA writable_schema=ON;
CREATE TABLE IF NOT EXISTS sqlite_sequence(name,seq);
DELETE FROM sqlite_sequence;
INSERT INTO sqlite_sequence VALUES('change',6);
CREATE INDEX task_parent on task (parent);
CREATE INDEX change_state on change (by, state);
CREATE INDEX change_hits on change (n) where hits is not null;
PRAGMA writable_schema=OFF;
COMMIT;
