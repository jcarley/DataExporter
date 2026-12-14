:setvar DatabaseName "Local"
:setvar DefaultDataPath ""

GO
:on error exit
:on error exit
GO
/*
Detect SQLCMD mode and disable script execution if SQLCMD mode is not supported.
*/
:setvar __IsSqlCmdEnabled "True"
GO
IF N'$(__IsSqlCmdEnabled)' NOT LIKE N'True'
    BEGIN
        PRINT N'SQLCMD mode must be enabled to successfully execute this script.';
        SET NOEXEC ON;
    END


GO
USE [$(DatabaseName)];


GO
PRINT N'Creating Table [dbo].[Customer]...';


GO
CREATE TABLE [dbo].[Customer] (
    [Id]   INT           NOT NULL,
    [Name] NVARCHAR (50) NOT NULL
);


GO
PRINT N'Creating View [dbo].[RemoteCustomers]...';


GO
CREATE VIEW [dbo].[RemoteCustomers]
AS
SELECT * FROM [TESTSRV].[Db].[dbo].[Customer];


GO
PRINT N'Update complete.';


GO
