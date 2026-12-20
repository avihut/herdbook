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
        finished_by text,
        check ((space is null) <> (parent is null))
    ) strict;
INSERT INTO task VALUES('xdv','nqh',NULL,1,'Rotate tokens',NULL,'todo',NULL,'normal',1797728732900,'you',1797728732900,NULL,NULL);
INSERT INTO task VALUES('hrk',NULL,'xdv',0,'Keep the old one valid',NULL,'done','auth/builder','high',1797728732922,'you',1797728732989,1797728732989,'auth/builder');
INSERT INTO task VALUES('rfx','nqh',NULL,0,'Write it all down','Some *text*.','todo',NULL,'normal',1797728732942,'you',1797728732984,NULL,NULL);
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
INSERT INTO change VALUES(1,1797728732900,'you','Add “Rotate tokens”','{"added":[{"task":{"id":"xdv","title":"Rotate tokens","body":null,"status":"todo","assignee":null,"importance":"normal","created":1797728732900,"created_by":"you","changed":1797728732900,"finished":null,"finished_by":null},"at":{"slot":{"space":"nqh"},"space":"nqh","prev":null,"next":null,"index":0,"order":0}}],"removed":[],"moved":[],"edited":[]}','on',NULL,NULL);
INSERT INTO change VALUES(2,1797728732922,'you','Add “Keep the old one valid”','{"added":[{"task":{"id":"hrk","title":"Keep the old one valid","body":null,"status":"todo","assignee":null,"importance":"normal","created":1797728732922,"created_by":"you","changed":1797728732922,"finished":null,"finished_by":null},"at":{"slot":{"task":"xdv"},"space":"nqh","prev":null,"next":null,"index":0,"order":1}}],"removed":[],"moved":[],"edited":[]}','on',NULL,NULL);
INSERT INTO change VALUES(3,1797728732942,'you','Add “Write it down”','{"added":[{"task":{"id":"rfx","title":"Write it down","body":null,"status":"todo","assignee":null,"importance":"normal","created":1797728732942,"created_by":"you","changed":1797728732942,"finished":null,"finished_by":null},"at":{"slot":{"space":"nqh"},"space":"nqh","prev":"xdv","next":null,"index":1,"order":2}}],"removed":[],"moved":[],"edited":[]}','on',NULL,NULL);
INSERT INTO change VALUES(4,1797728732963,'you','Start “Keep the old one valid”','{"added":[],"removed":[],"moved":[],"edited":[{"id":"hrk","fields":{"changed":[1797728732922,1797728732963],"status":["todo","doing"]}}]}','on',NULL,NULL);
INSERT INTO change VALUES(5,1797728732968,'you','Assign “Keep the old one valid” to auth/builder','{"added":[],"removed":[],"moved":[],"edited":[{"id":"hrk","fields":{"assignee":[null,"auth/builder"],"changed":[1797728732963,1797728732968]}}]}','on',NULL,NULL);
INSERT INTO change VALUES(6,1797728732973,'you','Make “Keep the old one valid” high importance','{"added":[],"removed":[],"moved":[],"edited":[{"id":"hrk","fields":{"changed":[1797728732968,1797728732973],"importance":["normal","high"]}}]}','on',NULL,NULL);
INSERT INTO change VALUES(7,1797728732979,'you','Edit the text of “Write it down”','{"added":[],"removed":[],"moved":[],"edited":[{"id":"rfx","fields":{"body":[null,"Some *text*."],"changed":[1797728732942,1797728732979]}}]}','on',NULL,NULL);
INSERT INTO change VALUES(8,1797728732984,'auth/builder','Edit “Write it down”','{"added":[],"removed":[],"moved":[],"edited":[{"id":"rfx","fields":{"changed":[1797728732979,1797728732984],"title":["Write it down","Write it all down"]}}]}','on',NULL,NULL);
INSERT INTO change VALUES(9,1797728732989,'auth/builder','Finish “Keep the old one valid”','{"added":[],"removed":[],"moved":[],"edited":[{"id":"hrk","fields":{"changed":[1797728732973,1797728732989],"finished":[null,1797728732989],"finished_by":[null,"auth/builder"],"status":["doing","done"]}}]}','on',NULL,NULL);
INSERT INTO change VALUES(10,1797728732994,'you','Move “Write it all down”','{"added":[],"removed":[],"moved":[{"id":"xdv","from":{"slot":{"space":"nqh"},"space":"nqh","prev":null,"next":"rfx","index":0,"order":0},"to":{"slot":{"space":"nqh"},"space":"nqh","prev":"rfx","next":null,"index":1,"order":1}}],"edited":[]}','on',NULL,NULL);
INSERT INTO change VALUES(11,1797728732999,'you','Add “Not needed”','{"added":[{"task":{"id":"bsm","title":"Not needed","body":null,"status":"todo","assignee":null,"importance":"normal","created":1797728732999,"created_by":"you","changed":1797728732999,"finished":null,"finished_by":null},"at":{"slot":{"space":"fcs"},"space":"fcs","prev":null,"next":null,"index":0,"order":0}}],"removed":[],"moved":[],"edited":[]}','on',NULL,NULL);
INSERT INTO change VALUES(12,1797728733019,'you','Delete “Not needed”','{"added":[],"removed":[{"task":{"id":"bsm","title":"Not needed","body":null,"status":"todo","assignee":null,"importance":"normal","created":1797728732999,"created_by":"you","changed":1797728732999,"finished":null,"finished_by":null},"at":{"slot":{"space":"fcs"},"space":"fcs","prev":null,"next":null,"index":0,"order":0}}],"moved":[],"edited":[]}','on',NULL,NULL);
INSERT INTO change VALUES(13,1797728733025,'you','Add “Undone again”','{"added":[{"task":{"id":"lhb","title":"Undone again","body":null,"status":"todo","assignee":null,"importance":"normal","created":1797728733025,"created_by":"you","changed":1797728733025,"finished":null,"finished_by":null},"at":{"slot":{"space":"fcs"},"space":"fcs","prev":null,"next":null,"index":0,"order":0}}],"removed":[],"moved":[],"edited":[]}','undone',NULL,NULL);
CREATE TABLE counter (next integer not null) strict;
INSERT INTO counter VALUES(7);
PRAGMA writable_schema=ON;
CREATE TABLE IF NOT EXISTS sqlite_sequence(name,seq);
DELETE FROM sqlite_sequence;
INSERT INTO sqlite_sequence VALUES('change',13);
CREATE INDEX task_parent on task (parent);
CREATE INDEX change_state on change (by, state);
CREATE INDEX change_hits on change (n) where hits is not null;
PRAGMA writable_schema=OFF;
COMMIT;
