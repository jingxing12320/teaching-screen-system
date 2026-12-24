PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
CREATE TABLE IF NOT EXISTS config_kv (k TEXT PRIMARY KEY, v TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS calendar_override (date TEXT PRIMARY KEY, type TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS labs (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, capacity INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS classes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, major TEXT, student_count INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS banner (id INTEGER PRIMARY KEY, content TEXT NOT NULL, level TEXT NOT NULL, expiresAt TEXT, visible INTEGER NOT NULL DEFAULT 1, scrollable INTEGER NOT NULL DEFAULT 0, scrollTime INTEGER NOT NULL DEFAULT 15);
CREATE TABLE IF NOT EXISTS projects (
 id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, mentor TEXT NOT NULL,
 member_count INTEGER NOT NULL DEFAULT 0, status TEXT NOT NULL DEFAULT 'reviewing', year INTEGER NOT NULL,
 excellent BOOLEAN NOT NULL DEFAULT 0, cover_url TEXT, students_json TEXT, description TEXT NOT NULL DEFAULT '',
 team_members_json TEXT, paper_url TEXT, paper_filename TEXT, video_url TEXT, video_filename TEXT,
 project_start_date DATETIME, project_end_date DATETIME,
 created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS sessions (
 id INTEGER PRIMARY KEY AUTOINCREMENT, lab_id INTEGER NOT NULL REFERENCES labs(id) ON DELETE CASCADE,
 date TEXT NOT NULL, period INTEGER NOT NULL, course TEXT NOT NULL, teacher TEXT NOT NULL, content TEXT,
 planned INTEGER NOT NULL, capacity INTEGER NOT NULL, allow_makeup INTEGER NOT NULL DEFAULT 0,
 duration INTEGER NOT NULL DEFAULT 2, class_names TEXT, UNIQUE(lab_id,date,period)
);
CREATE INDEX IF NOT EXISTS idx_sessions_date ON sessions(date);
CREATE INDEX IF NOT EXISTS idx_sessions_lab ON sessions(lab_id);
CREATE TABLE IF NOT EXISTS reservation_activity (
 id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'ROUND1_VOTING',
 round1EndTime DATETIME, capacityPerSlot INTEGER NOT NULL DEFAULT 60
);
CREATE TABLE IF NOT EXISTS time_slot (
 id INTEGER PRIMARY KEY AUTOINCREMENT, activityId INTEGER REFERENCES reservation_activity(id),
 dayOfWeek INTEGER NOT NULL, periodStr TEXT NOT NULL, voteCount INTEGER NOT NULL DEFAULT 0,
 isTop5 BOOLEAN NOT NULL DEFAULT 0, currentBooked INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS student_vote (
 id INTEGER PRIMARY KEY AUTOINCREMENT, activityId INTEGER REFERENCES reservation_activity(id),
 studentId TEXT NOT NULL, timeSlotId INTEGER REFERENCES time_slot(id), createdAt DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS reservation_record (
 id INTEGER PRIMARY KEY AUTOINCREMENT, activityId INTEGER REFERENCES reservation_activity(id), studentId TEXT NOT NULL,
 timeSlotId INTEGER REFERENCES time_slot(id), method TEXT NOT NULL DEFAULT 'LOTTERY', createdAt DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS student (studentId TEXT PRIMARY KEY, name TEXT NOT NULL, password TEXT NOT NULL, createdAt DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE INDEX IF NOT EXISTS idx_slots_activity ON time_slot(activityId);
CREATE INDEX IF NOT EXISTS idx_votes_activity_student ON student_vote(activityId,studentId,timeSlotId);
CREATE INDEX IF NOT EXISTS idx_votes_slot ON student_vote(timeSlotId,activityId);
CREATE INDEX IF NOT EXISTS idx_records_activity_student ON reservation_record(activityId,studentId);
CREATE INDEX IF NOT EXISTS idx_projects_year ON projects(year);
PRAGMA user_version = 1;
INSERT OR IGNORE INTO config_kv VALUES ('semesterStartMondayISO','2025-09-01');
INSERT OR IGNORE INTO banner VALUES (1,'实验成果可视化展示','info','2099-12-31T23:59:59+08:00',1,0,15);
