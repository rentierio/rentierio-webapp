from flask_wtf import FlaskForm
from wtforms import SelectField, PasswordField, SubmitField
from wtforms.validators import DataRequired


class SetUserPasswordForm(FlaskForm):
    username = SelectField('Uživatelské jméno', validators=[DataRequired()])
    password = PasswordField('Nové heslo', validators=[DataRequired()])
    submit = SubmitField('Nastavit heslo')
