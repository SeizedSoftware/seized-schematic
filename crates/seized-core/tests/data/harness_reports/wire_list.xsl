<?xml version="1.0" encoding="UTF-8"?>
<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
<xsl:output method="html" encoding="UTF-8"/>
<xsl:template match="/report">
<html><head><title><xsl:value-of select="@name"/></title>
<style>table{border-collapse:collapse}td,th{border:1px solid #999;padding:2px 6px}tr.main{background:#dfd}tr.totals{background:#ffd}</style>
</head><body><h1><xsl:value-of select="@name"/></h1>
<table><tr><xsl:for-each select="columns/column"><th><xsl:value-of select="."/></th></xsl:for-each></tr>
<xsl:for-each select="row"><tr class="{@kind}"><xsl:for-each select="*"><td><xsl:value-of select="."/></td></xsl:for-each></tr></xsl:for-each>
</table></body></html>
</xsl:template>
</xsl:stylesheet>
