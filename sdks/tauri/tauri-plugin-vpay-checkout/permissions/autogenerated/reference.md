## Default Permission

The four commands vpay's checkout needs, and nothing else.

#### Granted Permissions

`allow-show` lets the front end open the payer's browser on a checkout
session's own hosted URL, and `allow-dismiss` lets it end that window. Neither
command can read a payment's outcome, reach vpay's merchant API, or open a URL
the caller did not supply, so this set is the whole of the plugin's surface —
an application that grants it grants no more than the ability to send the
payer to a checkout page.

`allow-native-start` runs the native mobile-money sheet on Android and iOS: it
reads the checkout session, confirms with the payer's own number and follows
the payment, using only the publishable key and the session's client secret.
`allow-native-input` forwards the payer's taps to it. Neither can reach vpay's
merchant API.

#### This default permission set includes the following:

- `allow-show`
- `allow-dismiss`
- `allow-native-start`
- `allow-native-input`

## Permission Table

<table>
<tr>
<th>Identifier</th>
<th>Description</th>
</tr>


<tr>
<td>

`vpay-checkout:allow-dismiss`

</td>
<td>

Enables the dismiss command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`vpay-checkout:deny-dismiss`

</td>
<td>

Denies the dismiss command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`vpay-checkout:allow-native-input`

</td>
<td>

Enables the native_input command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`vpay-checkout:deny-native-input`

</td>
<td>

Denies the native_input command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`vpay-checkout:allow-native-start`

</td>
<td>

Enables the native_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`vpay-checkout:deny-native-start`

</td>
<td>

Denies the native_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`vpay-checkout:allow-show`

</td>
<td>

Enables the show command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`vpay-checkout:deny-show`

</td>
<td>

Denies the show command without any pre-configured scope.

</td>
</tr>
</table>
