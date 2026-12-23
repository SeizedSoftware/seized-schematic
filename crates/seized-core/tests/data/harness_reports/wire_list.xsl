<?xml version="1.0" encoding="UTF-8"?>
<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
<xsl:output method="html" encoding="UTF-8"/>
<xsl:template match="/report">
<html><head><title><xsl:value-of select="@name"/></title>
<style>table{border-collapse:collapse}td,th{border:1px solid #999;padding:2px 6px}tr.main{background:#dfd}tr.totals{background:#ffd}</style>
</head><body><h1><xsl:value-of select="@name"/></h1>
<table><tr><th>Name</th><th>Wire harness</th><th>Part number</th><th>From object</th><th>From pin</th><th>To object</th><th>To pin</th><th>Cross-section</th><th>Raw length</th><th>Global extra length</th><th>Extra length</th><th>Embedded length</th><th>Length</th><th>Stripping length from</th><th>Stripping length to</th><th>Coating from</th><th>Coating length from</th><th>Coating material from</th><th>Coating to</th><th>Coating length to</th><th>Coating material to</th></tr>
<xsl:for-each select="row"><tr class="{@kind}"><xsl:for-each select="*"><td><xsl:value-of select="."/></td></xsl:for-each></tr></xsl:for-each>
</table></body></html>
</xsl:template>
</xsl:stylesheet>
