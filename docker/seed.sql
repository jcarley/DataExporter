-- Idempotent: drops and recreates SeedDb and the REMOTE linked server.
-- AuditLog: the trigger is created AFTER Customer is seeded, so the 2,000
-- AuditLog rows are inserted explicitly and the total is exactly 2,000.
USE master;
GO
IF EXISTS (SELECT 1 FROM sys.servers WHERE name = 'REMOTE') EXEC sp_dropserver 'REMOTE', 'droplogins';
IF DB_ID('SeedDb') IS NOT NULL
BEGIN
  ALTER DATABASE SeedDb SET SINGLE_USER WITH ROLLBACK IMMEDIATE;
  DROP DATABASE SeedDb;
END
-- Not the server default, so the refresh must carry the collation across.
CREATE DATABASE SeedDb COLLATE Latin1_General_100_CI_AS_SC;
GO
-- Loopback to this instance; sa maps to itself.
EXEC sp_addlinkedserver @server = 'REMOTE', @srvproduct = '', @provider = 'MSOLEDBSQL', @datasrc = 'localhost';
EXEC sp_addlinkedsrvlogin @rmtsrvname = 'REMOTE', @useself = 'FALSE', @rmtuser = 'sa', @rmtpassword = 'DataExporter#2026';
GO
USE SeedDb;
GO
CREATE TABLE dbo.Customer (
  Id int IDENTITY(1000,3) PRIMARY KEY, -- starts at 1000, step 3: gaps
  FirstName nvarchar(50) NOT NULL,
  LastName nvarchar(50) NOT NULL
);
CREATE TABLE dbo.[Order Lines] (
  Id int IDENTITY(1,1) PRIMARY KEY,
  CustomerId int NOT NULL REFERENCES dbo.Customer(Id),
  Sku nvarchar(20) NOT NULL,
  Qty int NOT NULL
);
CREATE TABLE dbo.AuditLog (
  Id int IDENTITY(1,1) PRIMARY KEY,
  CustomerId int NOT NULL REFERENCES dbo.Customer(Id),
  Action nvarchar(20) NOT NULL
);
CREATE TABLE dbo.Invoice (
  Id int IDENTITY(1,1) PRIMARY KEY,
  InvoiceNo int NOT NULL,
  Net decimal(10,2) NOT NULL,
  Vat decimal(10,2) NOT NULL,
  Gross AS (Net + Vat),
  RowVer rowversion
);
CREATE SEQUENCE dbo.InvoiceNo AS int START WITH 500 INCREMENT BY 1;
GO
INSERT dbo.Customer (FirstName, LastName)
SELECT TOP (1000) CONCAT('First', n), CONCAT('Last', n)
FROM (SELECT ROW_NUMBER() OVER (ORDER BY (SELECT 1)) n FROM sys.all_objects a CROSS JOIN sys.all_objects b) t
ORDER BY n;
INSERT dbo.[Order Lines] (CustomerId, Sku, Qty)
SELECT TOP (5000) c.Id, CONCAT('SKU-', n), n % 7 + 1
FROM (SELECT TOP (5000) ROW_NUMBER() OVER (ORDER BY (SELECT 1)) n FROM sys.all_objects a CROSS JOIN sys.all_objects b) t
JOIN (SELECT Id, ROW_NUMBER() OVER (ORDER BY Id) rn FROM dbo.Customer) c ON c.rn = (t.n - 1) % 1000 + 1
ORDER BY n;
INSERT dbo.AuditLog (CustomerId, Action)
SELECT TOP (2000) c.Id, 'seed'
FROM (SELECT TOP (2000) ROW_NUMBER() OVER (ORDER BY (SELECT 1)) n FROM sys.all_objects a CROSS JOIN sys.all_objects b) t
JOIN (SELECT Id, ROW_NUMBER() OVER (ORDER BY Id) rn FROM dbo.Customer) c ON c.rn = (t.n - 1) % 1000 + 1
ORDER BY n;
INSERT dbo.Invoice (InvoiceNo, Net, Vat)
SELECT TOP (100) n, n * 10.00, n * 2.00
FROM (SELECT ROW_NUMBER() OVER (ORDER BY (SELECT 1)) n FROM sys.all_objects) t ORDER BY n;
-- Advance the sequence so current_value = 500 (next value 501).
DECLARE @x int = NEXT VALUE FOR dbo.InvoiceNo;
GO
CREATE TRIGGER dbo.trg_Customer_Audit ON dbo.Customer AFTER INSERT AS
  INSERT dbo.AuditLog (CustomerId, Action) SELECT Id, 'insert' FROM inserted;
GO
CREATE VIEW dbo.RemoteCustomers AS SELECT Id, FirstName, LastName FROM REMOTE.SeedDb.dbo.Customer;
GO
CREATE VIEW dbo.RemoteCustomerCount AS SELECT COUNT(*) AS N FROM dbo.RemoteCustomers;
GO
CREATE FUNCTION dbo.Fullname (@id int) RETURNS nvarchar(101) AS
BEGIN
  RETURN (SELECT FirstName + N' ' + LastName FROM dbo.Customer WHERE Id = @id);
END
GO
CREATE PROCEDURE dbo.GetCustomer @id int AS
  SELECT Id, dbo.Fullname(Id) AS Name FROM dbo.Customer WHERE Id = @id;
GO
CREATE PROCEDURE dbo.RemoteCustomerProc AS
  SELECT Id, FirstName, LastName FROM REMOTE.SeedDb.dbo.Customer;
GO
-- Every column type the bulk copy must carry exactly: NULLs, minimums, maximums,
-- non-ASCII text (varchar within the cp1252 code page), and (max) values at the
-- largest size the bulk copy supports (64 KB). Literals use CHAR/NCHAR so this file stays ASCII.
CREATE TABLE dbo.AllTypes (
  Id int NOT NULL PRIMARY KEY,
  Dt datetime NULL, Sdt smalldatetime NULL, SdtNn smalldatetime NOT NULL DEFAULT '2000-01-01',
  Dt2 datetime2(7) NULL, D date NULL, T time(7) NULL, Dto datetimeoffset(7) NULL,
  B bit NULL, M money NULL, Sm smallmoney NULL, F float NULL, R real NULL,
  Ti tinyint NULL, Si smallint NULL, Bi bigint NULL, N numeric(38,10) NULL, G uniqueidentifier NULL,
  C char(10) NULL, Nc nchar(10) NULL, Vc varchar(50) NULL, Nv nvarchar(50) NULL,
  VcMax varchar(max) NULL, NvMax nvarchar(max) NULL,
  Bin binary(4) NULL, Vb varbinary(16) NULL, VbMax varbinary(max) NULL
);
GO
INSERT dbo.AllTypes (Id) VALUES (1);
INSERT dbo.AllTypes VALUES (2,
  '1753-01-01T00:00:00', '1900-01-01 00:00', '1900-01-01 00:00',
  '0001-01-01', '0001-01-01', '00:00:00', '0001-01-01T00:00:00-14:00',
  0, -922337203685477.5808, -214748.3648, -1.79E+308, -3.40E+38,
  0, -32768, -9223372036854775808, -9999999999999999999999999999.9999999999, '00000000-0000-0000-0000-000000000000',
  '', N'', '', N'', '', N'', 0x00000000, 0x, 0x);
INSERT dbo.AllTypes VALUES (3,
  '9999-12-31T23:59:59.997', '2079-06-06 23:59', '2079-06-06 23:59',
  '9999-12-31T23:59:59.9999999', '9999-12-31', '23:59:59.9999999', '9999-12-31T23:59:59.9999999+14:00',
  1, 922337203685477.5807, 214748.3647, 1.79E+308, 3.40E+38,
  255, 32767, 9223372036854775807, 9999999999999999999999999999.9999999999, 'FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF',
  REPLICATE(CHAR(233), 10), REPLICATE(NCHAR(1076), 10), REPLICATE(CHAR(233), 50), REPLICATE(NCHAR(35486), 50),
  REPLICATE(CAST(CHAR(233) AS varchar(max)), 65535), REPLICATE(CAST(NCHAR(35486) AS nvarchar(max)), 32767),
  0xFFFFFFFF, 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF, CAST(REPLICATE(CAST('x' AS varchar(max)), 65535) AS varbinary(max)));
INSERT dbo.AllTypes VALUES (4,
  '2024-02-29T13:45:30.123', '2024-02-29 13:45', '2024-02-29 13:45',
  '2024-02-29T13:45:30.1234567', '2024-02-29', '13:45:30.1234567', '2024-02-29T13:45:30.1234567+05:30',
  1, 922337203685.4775, 1.5, 0.1, 0.1,
  7, 7, 7, 1.5, '6F9619FF-8B86-D011-B42D-00C04FC964FF',
  'caf' + CHAR(233), N'' + NCHAR(26085) + NCHAR(26412),
  CAST(N'caf' + NCHAR(233) + N' na' + NCHAR(239) + N've ' + NCHAR(8364) AS varchar(50)),
  N'' + NCHAR(937) + NCHAR(956) + N' ' + NCHAR(0xD83D) + NCHAR(0xDE00),
  CAST(N'caf' + NCHAR(233) + N' ' + NCHAR(8364) AS varchar(max)), N'' + NCHAR(937) + N' ' + NCHAR(0xD83D) + NCHAR(0xDE00),
  0x01, 0x0102, 0x00FF);
GO
-- The same values plus an xml column, so they go through the insert path's parameter encoder too.
SELECT *, CAST(N'<a/>' AS xml) AS X INTO dbo.AllTypesXml FROM dbo.AllTypes;
ALTER TABLE dbo.AllTypesXml ADD PRIMARY KEY (Id);
GO
-- xml can't go through the bulk copy, so this table takes the insert path: a declaration,
-- non-ASCII text, a NULL and a 300 KB document.
CREATE TABLE dbo.Documents (Id int IDENTITY(1,1) PRIMARY KEY, Title nvarchar(100) NOT NULL, Body xml NULL);
GO
INSERT dbo.Documents (Title, Body) VALUES
  (N'plain', N'<doc>a</doc>'),
  (N'declared', N'<?xml version="1.0"?><doc>' + NCHAR(252) + N' ' + NCHAR(26481) + NCHAR(20140) + N'</doc>'),
  (N'empty', NULL),
  (N'large', N'<doc>' + REPLICATE(CAST(N'z' AS nvarchar(max)), 150000) + N'</doc>');
GO
-- image can't go through the bulk copy either: a NULL, an empty, a short and a 200 KB value.
-- text and ntext, its usual neighbours, aren't allowed in the database's own _SC collation.
CREATE TABLE dbo.Pictures (Id int IDENTITY(1,1) PRIMARY KEY, Img image NULL,
  Note ntext COLLATE Latin1_General_CI_AS NULL, Old text COLLATE Latin1_General_CI_AS NULL);
GO
INSERT dbo.Pictures (Img, Note, Old) VALUES (NULL, NULL, NULL), (0x, N'', ''), (0x00FF10, N'' + NCHAR(26085), CHAR(233) + CHAR(128)),
  (CAST(REPLICATE(CAST('xyz' AS varchar(max)), 70000) AS varbinary(max)), REPLICATE(CAST(NCHAR(26085) AS nvarchar(max)), 70000),
   REPLICATE(CAST(CHAR(233) AS varchar(max)), 70000));
GO
-- 5,000 small rows then one 200 KB row: the bulk copy fails mid-stream and falls back to inserts.
-- Latin holds cp1252 text (e acute, u umlaut, pound, euro) on a few rows, around the big row too.
-- Id 17 is deleted so the identity gap must be kept.
CREATE TABLE dbo.Notes (Id int IDENTITY(1,1) PRIMARY KEY, Body nvarchar(max) NULL, Latin varchar(max) NULL);
CREATE TABLE dbo.NoteTags (Id int PRIMARY KEY, NoteId int NOT NULL REFERENCES dbo.Notes(Id));
GO
INSERT dbo.Notes (Body, Latin)
SELECT TOP (5000) CONCAT(N'note ', n),
  CASE WHEN n % 1000 = 0 OR n >= 4998 THEN 'caf' + CHAR(233) + ' ' + CHAR(252) + ' ' + CHAR(163) + ' ' + CHAR(128) END
FROM (SELECT ROW_NUMBER() OVER (ORDER BY (SELECT 1)) n FROM sys.all_objects a CROSS JOIN sys.all_objects b) t
ORDER BY n;
INSERT dbo.Notes (Body, Latin) VALUES
  (REPLICATE(CAST(N'' + NCHAR(35486) + N'x' AS nvarchar(max)), 50000), 'caf' + CHAR(233) + ' ' + CHAR(252) + ' ' + CHAR(163) + ' ' + CHAR(128));
DELETE dbo.Notes WHERE Id = 17;
INSERT dbo.NoteTags (Id, NoteId)
SELECT TOP (10) n, n AS NoteId FROM (SELECT ROW_NUMBER() OVER (ORDER BY (SELECT 1)) n FROM sys.all_objects) t ORDER BY n;
GO
-- varchar holding UTF-8: the server sends it to tiberius as nvarchar. The xml copy takes the insert path.
CREATE TABLE dbo.Utf8Latin (Id int NOT NULL PRIMARY KEY, V varchar(50) COLLATE Latin1_General_100_CI_AS_SC_UTF8 NULL, C char(20) COLLATE Latin1_General_100_CI_AS_SC_UTF8 NULL);
GO
INSERT dbo.Utf8Latin VALUES (1, N'caf' + NCHAR(233) + N' ' + NCHAR(26085) + NCHAR(8364), N'' + NCHAR(1076)), (2, NULL, NULL), (3, '', 'plain');
SELECT *, CAST(N'<a/>' AS xml) AS X INTO dbo.Utf8LatinXml FROM dbo.Utf8Latin;
ALTER TABLE dbo.Utf8LatinXml ADD PRIMARY KEY (Id);
GO
