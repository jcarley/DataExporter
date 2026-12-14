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
CREATE DATABASE SeedDb;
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
